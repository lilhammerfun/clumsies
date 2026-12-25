//! All client-visible errors use stable codes and redacted explanations.
use clumsies_bridge::api::Problem;
use clumsies_memory::RuleError;

pub(super) type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub(super) enum Error {
    #[error(transparent)]
    Rule(#[from] RuleError),
    #[error("local storage failed")]
    Storage(Box<hawdb::HawDBError>),
    #[error("invalid local data")]
    Json(#[from] serde_json::Error),
    #[error("could not read or write the personal directory")]
    Io(#[from] std::io::Error),
    #[error("the content checksum or identity did not match")]
    Integrity,
    #[error("not found")]
    Missing,
    #[error("permission denied")]
    Denied,
    #[error("please sign in")]
    SignedOut,
    #[error("account changed")]
    Switched,
    #[error("the local credential store is unavailable")]
    Credentials,
    #[error("offline")]
    Offline,
    #[error("request failed")]
    Service(Problem),
}
impl Error {
    pub(super) fn problem(&self) -> Problem {
        let (code, message) = match self {
            Self::Rule(RuleError::StaleRevision) => (
                "stale",
                "内容已有更新。请重新打开这条记录，再决定是否修改。",
            ),
            Self::Rule(RuleError::SourceUnavailable) => {
                ("unavailable", "原始记录已移除。请返回详情查看保留的内容。")
            }
            Self::Rule(RuleError::InvalidTransition) => (
                "transition",
                "暂时无法这样修改这条记录。请重新打开详情，查看可用操作。",
            ),
            Self::Rule(RuleError::InvalidTarget) => (
                "target",
                "找不到这条反馈对应的回答或操作。请确认它来自同一次对话。",
            ),
            Self::Rule(RuleError::Invalid(field)) => ("invalid", invalid_input(field)),
            Self::Missing => ("missing", "找不到这条记录，可能已删除。"),
            Self::Denied => (
                "denied",
                "没有访问权限。请在这台电脑上检查「接入与导入」和「记忆权限」。",
            ),
            Self::SignedOut => ("signed_out", "请先登录个人账号。"),
            Self::Switched => (
                "switched",
                "当前账号已更换。请关闭这个窗口，重新打开 Clumsies。",
            ),
            Self::Credentials => (
                "credentials",
                "无法访问本机凭据。请检查系统是否允许 Clumsies 读取和保存凭据。",
            ),
            Self::Offline => ("offline", "无法连接 Clumsies，请检查网络后重试。"),
            Self::Integrity => ("integrity", "无法确认记录是否完整，已停止读取。"),
            Self::Service(problem) => return problem.clone(),
            Self::Storage(error) => storage_problem(error),
            Self::Json(_) | Self::Io(_) => (
                "storage",
                "无法读写本机数据。请检查磁盘剩余空间和文件访问权限。",
            ),
        };
        Problem::new(code, message)
    }
}

fn storage_problem(error: &hawdb::HawDBError) -> (&'static str, &'static str) {
    use hawdb::HawDBError;
    let too_large = match error {
        HawDBError::LiveOverlayLimitExceeded { limit, .. } => limit.single_commit,
        HawDBError::WalLimitExceeded { limit, .. } => !limit.fits_after_checkpoint,
        HawDBError::BranchBusy { .. } => false,
        _ => return ("storage", "无法读写本机记忆库。"),
    };
    if too_large {
        ("storage_limit", "本次写入的数据量超过了记忆库的单次上限。")
    } else {
        ("storage_busy", "本机记忆库正忙，请稍后重试。")
    }
}

// The rule name is a diagnostic for maintainers. It can describe a nested
// field or a protocol invariant with no counterpart in the desktop form.
fn invalid_input(field: &str) -> &'static str {
    match field {
        "service URL" | "HTTPS service URL" => {
            "请填写完整的服务地址。远程地址需以 https:// 开头，地址中不能包含账号、密码、查询参数或片段。"
        }
        "budget outside 0–60000 ms" => "检索时间上限应为 0 到 60000 毫秒之间的整数。",
        "search length" => "搜索内容过长。请缩短到 1024 字节以内，或只输入几个关键词。",
        "meaning or limits" => {
            "请检查记忆内容、画像标题、适用范围、主题和给智能体的建议是否为空或过长。"
        }
        "ambiguous project" => "有多个同名项目。请选择带有仓库标识的项目，再保存更正。",
        "identity binding" => "无法核对这次变更的依据。请重新打开节点详情。",
        "project identity" | "entity or aliases" | "project participants" => {
            "请核对项目名称和实体名称。项目名称不能包含目录、网址或账号。"
        }
        "unresolved reference" => "请先选择适用项目，或明确标为未指定。",
        "identity selection" => {
            "请核对所选节点的有效记录。一次最多可处理 512 条，每条只能选择一次。"
        }
        "identity target" => "请重新选择要更正的节点，合并时需选择两个不同的节点。",
        "ambiguous participant" => "无法确定所指的对象。请先核对同名节点和对应的原话。",
        "conditions or exceptions" => {
            "请检查匹配词、例外和理由。每个词不能超过 256 字节，理由不能超过 4096 字节。"
        }
        "permissions" => "请检查接入的应用名称。要同步对话原文，请先开启「同步个人记忆」。",
        "external analysis service" => "请先配置反馈判断服务，再开启「分析对话反馈」。",
        "record size" | "observation size" | "import batch" => "内容过长。请拆成较短的片段再试。",
        "source identity was reused" | "request identity was reused" => {
            "这个编号已用于其他内容。新消息或新请求需要使用新的编号。"
        }
        "expected a user prompt" => "请提供用户的提问，回答和工具结果应单独记录。",
        "event timestamp" => "无法识别消息时间。请检查会话中的时间格式。",
        "adoption count" | "adoption outside offered revisions" => {
            "请只提交这次检索返回且实际使用的记录。每个版本只能提交一次。"
        }
        "capacity cue" => "请用简短的关键词查找这条记录。",
        "proposal references or conditions" | "initial evidence or origin" => {
            "请核对这条记忆引用的对话和适用条件。"
        }
        "recall request" | "observation" | "source identity" => {
            "请检查应用名称、会话编号、消息编号和正文。"
        }
        "current state" | "revision" => "这条记忆的版本信息不完整。请重新打开详情后再试。",
        _ => "记录格式有误。请核对内容，并确认客户端与个人服务的版本兼容。",
    }
}

impl From<hawdb::HawDBError> for Error {
    fn from(source: hawdb::HawDBError) -> Self {
        Self::Storage(Box::new(source))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_overlay_and_an_oversized_write_need_different_actions() {
        use hawdb::{HawDBError, LiveOverlayKind::Row, LiveOverlayLimitError};
        let problem = |limit| {
            Error::from(HawDBError::LiveOverlayLimitExceeded {
                limit: Box::new(limit),
                message: "private diagnostic".into(),
            })
            .problem()
        };
        let busy = problem(LiveOverlayLimitError::retained(Row, 1, 10, 8, 99, 10, 100));
        let large = problem(LiveOverlayLimitError::single_commit(
            Row,
            Some(1),
            Some(101),
            10,
            100,
        ));
        assert_eq!(busy.code, "storage_busy");
        assert_eq!(large.code, "storage_limit");
        for error in [busy, large] {
            assert!(!error.message.contains("磁盘"));
            assert!(!error.message.contains("private diagnostic"));
        }
    }

    #[test]
    fn invalid_fields_provide_guidance_without_exposing_values() {
        let invalid = super::super::http::endpoint("http://private:secret@example.org")
            .unwrap_err()
            .problem();
        assert_eq!(invalid.code, "invalid");
        assert!(invalid.message.contains("https://"));
        assert!(!invalid.message.contains("secret"));

        let length = Error::from(RuleError::Invalid("search length")).problem();
        assert!(length.message.contains("1024"));
        let unknown = Error::from(RuleError::Invalid("private diagnostic")).problem();
        assert_eq!(unknown.code, "invalid");
        assert!(!unknown.message.contains("private diagnostic"));
    }
}
