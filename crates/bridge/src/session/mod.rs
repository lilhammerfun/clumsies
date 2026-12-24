//! Import a file selected by its owner. Replays use upstream event keys.
//! Stream bounded JSONL lines; never scan host directories in the background.
mod claude;
mod parse;

use crate::{
    api::{Command, Envelope, Problem},
    ipc::Client,
};
use clumsies_memory::{Id, experience::ObservationInput};
use serde::{Deserialize, Serialize};
use std::path::Path;
use tokio::{
    fs::File,
    io::{AsyncBufReadExt, AsyncReadExt, BufReader},
};

const MAX_LINE: usize = 4 * 1024 * 1024;

/// Small commits give foreground requests a chance to acquire the writer.
pub const PAGE_EVENTS: usize = 8;
const PAGE_BYTES: usize = 1024 * 1024;

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImportStatus {
    Added,
    Duplicate,
    Unavailable,
    Invalid,
}

#[derive(Clone, Serialize, Default)]
pub struct ImportReport {
    pub lines: u64,
    pub stopped: bool,
    pub imported: u64,
    pub duplicates: u64,
    pub skipped: u64,
    pub partial: u64,
    pub invalid: u64,
    pub first_invalid_line: Option<u64>,
}

impl ImportReport {
    fn invalid_line(&mut self, line: u64) {
        self.invalid += 1;
        self.first_invalid_line = Some(self.first_invalid_line.map_or(line, |old| old.min(line)));
    }
}

fn unreadable(_: std::io::Error) -> Problem {
    Problem::new("session_file", "无法读取会话文件，请检查路径和访问权限。")
}

pub async fn import_file(
    client: &Client,
    library: Id,
    path: &Path,
) -> Result<ImportReport, Problem> {
    import_with_progress(client, library, path, |_| true).await
}

/// Callbacks report already committed work. Stopping never rolls back an
/// earlier page, so the caller can resume by selecting the same file again.
pub async fn import_with_progress(
    client: &Client,
    library: Id,
    path: &Path,
    mut progress: impl FnMut(&ImportReport) -> bool,
) -> Result<ImportReport, Problem> {
    let file = File::open(path).await.map_err(unreadable)?;
    if !file.metadata().await.map_err(unreadable)?.is_file() {
        return Err(Problem::new("session_file", "请选择 JSONL 会话文件。"));
    }
    let mut reader = BufReader::new(file);
    let mut report = ImportReport::default();
    let mut parser = parse::Transcript::default();
    let mut line = Vec::new();
    let mut batch = Batch::default();
    if !progress(&report) {
        report.stopped = true;
        return Ok(report);
    }
    loop {
        if report.lines > 0 && report.lines.is_multiple_of(128) && !progress(&report) {
            report.stopped = true;
            return Ok(report);
        }
        line.clear();
        let count = (&mut reader)
            .take(MAX_LINE as u64 + 1)
            .read_until(b'\n', &mut line)
            .await
            .map_err(unreadable)?;
        if count == 0 {
            break;
        }
        report.lines += 1;
        if count > MAX_LINE {
            while !line.ends_with(b"\n") {
                line.clear();
                let count = (&mut reader)
                    .take(65536)
                    .read_until(b'\n', &mut line)
                    .await
                    .map_err(unreadable)?;
                if count == 0 {
                    break;
                }
            }
            report.invalid_line(report.lines);
            continue;
        }
        let body = line.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&line);
        if body.iter().all(u8::is_ascii_whitespace) {
            report.skipped += 1;
            continue;
        }
        let Ok(events) = parser.parse(body) else {
            report.invalid_line(report.lines);
            continue;
        };
        if events.is_empty() {
            report.skipped += 1;
        }
        for event in events {
            if batch.bytes + event.text.len() > PAGE_BYTES {
                batch.flush(client, library, &mut report).await?;
                if !progress(&report) {
                    report.stopped = true;
                    return Ok(report);
                }
            }
            batch.bytes += event.text.len();
            batch.origins.push((report.lines, event.partial));
            batch.events.push(event);
            if batch.events.len() == PAGE_EVENTS {
                batch.flush(client, library, &mut report).await?;
                if !progress(&report) {
                    report.stopped = true;
                    return Ok(report);
                }
            }
        }
    }
    batch.flush(client, library, &mut report).await?;
    Ok(report)
}

#[derive(Default)]
struct Batch {
    bytes: usize,
    origins: Vec<(u64, bool)>,
    events: Vec<ObservationInput>,
}

impl Batch {
    async fn flush(
        &mut self,
        client: &Client,
        library: Id,
        report: &mut ImportReport,
    ) -> Result<(), Problem> {
        if self.events.is_empty() {
            return Ok(());
        }
        let value = client
            .call(Envelope {
                library: Some(library),
                command: Command::Import(std::mem::take(&mut self.events)),
            })
            .await?;
        let mismatch = || Problem::new("protocol", "本机服务版本不一致。");
        let result: Vec<ImportStatus> = serde_json::from_value(value).map_err(|_| mismatch())?;
        if result.len() != self.origins.len() {
            return Err(mismatch());
        }
        for (status, (line, partial)) in result.into_iter().zip(self.origins.drain(..)) {
            match status {
                ImportStatus::Added => {
                    report.imported += 1;
                    report.partial += u64::from(partial);
                }
                ImportStatus::Duplicate => report.duplicates += 1,
                ImportStatus::Unavailable => report.skipped += 1,
                ImportStatus::Invalid => report.invalid_line(line),
            }
        }
        self.bytes = 0;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ipc::{Reply, Server, Service};
    use std::{
        collections::HashSet,
        sync::{Arc, Mutex},
    };

    #[derive(Default)]
    struct Journal(Mutex<HashSet<Id>>);

    impl Service for Journal {
        async fn handle(&self, request: Envelope) -> Reply {
            let Command::Import(events) = request.command else {
                panic!("unexpected request")
            };
            assert!(events.len() <= PAGE_EVENTS);
            let mut seen = self.0.lock().unwrap();
            let result: Vec<_> = events
                .into_iter()
                .map(|event| {
                    if seen.insert(event.source.id()) {
                        ImportStatus::Added
                    } else {
                        ImportStatus::Duplicate
                    }
                })
                .collect();
            Ok(serde_json::json!(result))
        }
        async fn close(&self) {}
    }

    #[tokio::test]
    async fn stop_after_first_commit_then_replay_skips_only_committed_events() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("session.jsonl");
        let messages: Vec<_> = (0..PAGE_EVENTS + 1)
            .map(|i| {
                serde_json::json!({
                    "sessionId":"test","type":"user","uuid":i.to_string(),
                    "message":{"content":format!("visible message {i}")}
                })
                .to_string()
            })
            .collect();
        tokio::fs::write(&file, messages.join("\n")).await.unwrap();
        let root = dir.path().join("library");
        let server = Server::bind(&root).unwrap();
        let journal = Arc::new(Journal::default());
        let task = tokio::spawn(server.run(journal.clone(), std::future::pending()));
        let client = Client::new(root);
        let library = Id::new_v4();
        let report = import_with_progress(&client, library, &file, |p| p.imported == 0)
            .await
            .unwrap();
        assert!(report.stopped);
        assert_eq!(report.imported, PAGE_EVENTS as u64);
        assert_eq!(journal.0.lock().unwrap().len(), PAGE_EVENTS);
        let report = import_file(&client, library, &file).await.unwrap();
        assert!(!report.stopped);
        assert_eq!(report.duplicates, PAGE_EVENTS as u64);
        assert_eq!(report.imported, 1);
        client
            .call(Envelope {
                library: None,
                command: Command::Shutdown,
            })
            .await
            .unwrap();
        task.await.unwrap().unwrap();
    }
}
