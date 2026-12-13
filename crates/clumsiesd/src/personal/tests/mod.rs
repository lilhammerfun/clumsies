//! Local tests exercise the real schema, FTS, serialization and transactions.
//! No account credentials, installed agents or external model services.
mod analysis;
mod cloud;
mod controls;
mod hybrid;
mod ingestion;
mod persistence;
mod retrieval;

use super::{
    Error,
    observation::SourceAccess,
    store::{self, Statements, Store},
};
use clumsies_bridge::library::Receipt;
use clumsies_memory::{
    Id,
    experience::{Actor, ObservationInput, Source},
    record::Document,
};

struct Library {
    db: Store,
    _dir: tempfile::TempDir,
}

impl Library {
    async fn open() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let db = Store::open(dir.path(), Id::new_v4()).await.unwrap();
        let mut settings = db.settings().await.unwrap();
        settings.values.hosts.push("test".into());
        db.configure(settings.version, settings.values)
            .await
            .unwrap();
        Self { db, _dir: dir }
    }
    async fn event(&self, session: &str, event: &str, actor: Actor, text: &str) -> Receipt {
        self.db
            .observe(input(session, event, actor, text), SourceAccess::Host, None)
            .await
            .unwrap()
    }
    async fn document(&self, id: Id) -> Document {
        self.db
            .read(move |tx| store::fetch(tx, id))
            .await
            .unwrap()
            .unwrap()
    }
    async fn count(&self, query: &'static str) -> i64 {
        self.db.read(move |tx| tx.count(query, &[])).await.unwrap()
    }
}

fn input(session: &str, event: &str, actor: Actor, text: &str) -> ObservationInput {
    ObservationInput {
        source: Source {
            host: "test".into(),
            session: session.into(),
            event: event.into(),
        },
        actor,
        text: text.into(),
        occurred_at: None,
        response_to: None,
        experience: None,
        recall_id: None,
        partial: false,
    }
}
