pub mod llm;
pub mod rules;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Label {
    Important,
    Amazon,
    Junk,
    Other,
}

impl Label {
    pub fn as_str(&self) -> &'static str {
        match self {
            Label::Important => "important",
            Label::Amazon => "amazon",
            Label::Junk => "junk",
            Label::Other => "other",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Classification {
    pub label: Label,
    pub tldr: Option<String>,
    pub importance: u8,
}

pub trait Summarizer: Send + Sync {
    fn classify(
        &self,
        msg: &crate::gmail::client::RawMessage,
    ) -> impl std::future::Future<Output = anyhow::Result<Classification>> + Send;
}

/// Two-stage classify: rules first, LLM fallback.
pub async fn classify_message<S: Summarizer>(
    msg: &crate::gmail::client::RawMessage,
    llm: &S,
) -> anyhow::Result<Classification> {
    if let Some(label) = rules::try_label(msg) {
        return Ok(Classification {
            label,
            tldr: None,
            importance: match label {
                Label::Important => 80,
                Label::Amazon => 40,
                Label::Junk => 0,
                Label::Other => 20,
            },
        });
    }
    llm.classify(msg).await
}
