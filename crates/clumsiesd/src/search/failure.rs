#[derive(Debug, thiserror::Error)]
#[error("{code}")]
pub(crate) struct SearchFailure {
    pub(crate) code: &'static str,
    pub(crate) message: String,
}

impl SearchFailure {
    pub(super) fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }

    pub(crate) fn model(message: impl Into<String>) -> Self {
        Self::new("search_model_unavailable", message)
    }

    pub(crate) fn vector(message: impl Into<String>) -> Self {
        Self::new("search_vector_corrupt", message)
    }
}
