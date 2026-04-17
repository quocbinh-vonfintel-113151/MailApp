pub mod llm;
pub mod rules;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Label {
    /// Needs the user's reply or action: unpaid invoices, questions,
    /// recruiter outreach expecting a response, scheduling.
    Respond,
    /// Important but informational — no reply needed: security alerts,
    /// lease notices, policy updates, legal correspondence.
    Important,
    /// Past-tense transaction records: paid invoices, order confirmations,
    /// shipping notifications already delivered, receipts.
    Archive,
    /// Rules didn't match and the LLM classifier was unreachable. The
    /// worker will re-examine these on every cycle until Ollama responds.
    Pending,
    /// Everything else: newsletters, promotional mail, bulk senders, and
    /// Amazon transactional mail whose value is surfaced via the calendar.
    Other,
}

impl Label {
    pub fn as_str(&self) -> &'static str {
        match self {
            Label::Respond => "respond",
            Label::Important => "important",
            Label::Archive => "archive",
            Label::Pending => "pending",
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
                Label::Respond => 90,
                Label::Important => 70,
                Label::Archive => 30,
                Label::Pending => 50,
                Label::Other => 10,
            },
        });
    }
    llm.classify(msg).await
}
