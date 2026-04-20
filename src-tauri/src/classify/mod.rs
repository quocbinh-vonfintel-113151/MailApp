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
    /// User-driven label: message was in Respond and the user explicitly
    /// marked it as handled. The classifier never produces this on its
    /// own -- it's only reachable through the "Mark responded" action.
    Responded,
}

impl Label {
    pub fn as_str(&self) -> &'static str {
        match self {
            Label::Respond => "respond",
            Label::Important => "important",
            Label::Archive => "archive",
            Label::Pending => "pending",
            Label::Other => "other",
            Label::Responded => "responded",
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

/// Two-stage classify: rules first, LLM fallback. Either path ends in
/// the noreply override so a system-generated sender can never land in
/// Respond regardless of how it got there.
pub async fn classify_message<S: Summarizer>(
    msg: &crate::gmail::client::RawMessage,
    llm: &S,
) -> anyhow::Result<Classification> {
    let mut classification = if let Some(label) = rules::try_label(msg) {
        Classification {
            label,
            tldr: None,
            importance: match label {
                Label::Respond => 90,
                Label::Important => 70,
                Label::Archive => 30,
                Label::Pending => 50,
                Label::Other => 10,
                Label::Responded => 20,
            },
        }
    } else {
        llm.classify(msg).await?
    };

    // Hard override applied to BOTH the rules and LLM paths: a no-reply
    // sender means no human is listening, so the `respond` label is
    // nonsensical. This catches e.g. purchase-noreply@twitch.tv invoice
    // receipts that the regex rules (bare "invoice" match) would
    // otherwise route to Respond.
    if classification.label == Label::Respond && is_noreply_sender(&msg.from) {
        let subj = msg.subject.to_ascii_lowercase();
        classification.label = if looks_like_past_tense_receipt(&subj) {
            Label::Archive
        } else {
            Label::Important
        };
        classification.importance = classification.importance.min(40);
    }
    // Second override: "Explanation of Benefits" / "EOB" / health
    // insurance portal notifications should live in Archive, not
    // Important. They're routine statement pointers, not medical action
    // items. Applies regardless of how the LLM labeled them.
    if matches!(classification.label, Label::Important | Label::Respond)
        && looks_like_insurance_statement(&msg.subject, &msg.from)
    {
        classification.label = Label::Archive;
        classification.importance = classification.importance.min(30);
    }
    Ok(classification)
}

fn looks_like_past_tense_receipt(subj_lc: &str) -> bool {
    subj_lc.contains("invoice")
        || subj_lc.contains("receipt")
        || subj_lc.contains("order ")
        || subj_lc.contains("payment")
        || subj_lc.contains("shipped")
        || subj_lc.contains("delivered")
        || subj_lc.contains("refund")
}

fn looks_like_insurance_statement(subject: &str, from: &str) -> bool {
    let s = subject.to_ascii_lowercase();
    let f = from.to_ascii_lowercase();
    let subj_hits = s.contains("explanation of benefits")
        || s.contains(" eob")
        || s.starts_with("eob")
        || s.contains("benefits statement")
        || s.contains("new eob")
        || s.contains("benefits is available")
        || s.contains("benefits are available");
    let insurer_domains = [
        "uhc.com",
        "unitedhealthcare",
        "aetna.com",
        "cigna.com",
        "bcbs",
        "bluecross",
        "kaiser",
        "anthem.com",
        "humana.com",
        "edelivery", // covers eDelivery.uhc.com, eDelivery.aetna.com, etc.
    ];
    let sender_hit = insurer_domains.iter().any(|d| f.contains(d));
    subj_hits || (sender_hit && s.contains("benefits"))
}

/// True when the sender address is a system / no-reply mailbox. Covers
/// common variants: noreply@, no-reply@, donotreply@, do-not-reply@,
/// purchase-noreply@, notifications@, billing@, receipts@, mailer-daemon.
fn is_noreply_sender(from: &str) -> bool {
    let f = from.to_ascii_lowercase();
    const NEEDLES: &[&str] = &[
        "noreply",
        "no-reply",
        "donotreply",
        "do-not-reply",
        "purchase-noreply",
        "notifications@",
        "automated@",
        "mailer-daemon",
        "billing@",
        "receipts@",
        "invoice@",
    ];
    NEEDLES.iter().any(|n| f.contains(n))
}

#[cfg(test)]
mod tests {
    use super::*;

    // --- is_noreply_sender -----------------------------------------------

    #[test]
    fn noreply_variants_match() {
        let addrs = [
            "noreply@example.com",
            "no-reply@example.com",
            "NoReply@EXAMPLE.com",
            "donotreply@example.com",
            "do-not-reply@example.com",
            "purchase-noreply@twitch.tv",
            "notifications@eDelivery.uhc.com",
            "billing@acme.com",
            "receipts@acme.com",
            "invoice@acme.com",
            "MAILER-DAEMON@gmail.com",
            "automated@service.com",
        ];
        for a in addrs {
            assert!(is_noreply_sender(a), "expected noreply for {a}");
        }
    }

    #[test]
    fn human_senders_dont_match() {
        let addrs = [
            "alex.daquila@alteryx.com",
            "mom@gmail.com",
            "amal.vinod@alteryx.com",
            "vpotter@costar.com",
            "support@virtahealth.com",
        ];
        for a in addrs {
            assert!(!is_noreply_sender(a), "unexpected noreply for {a}");
        }
    }

    // --- looks_like_past_tense_receipt -----------------------------------

    #[test]
    fn past_tense_receipt_keywords() {
        for s in [
            "invoice receipt",
            "your invoice is here",
            "payment received",
            "shipment shipped today",
            "your package was delivered",
            "order 123 confirmation",
            "refund issued",
        ] {
            assert!(
                looks_like_past_tense_receipt(s),
                "expected past-tense match for {s:?}",
            );
        }
    }

    #[test]
    fn action_required_subjects_are_not_past_tense() {
        for s in [
            "security alert",
            "update your password",
            "new sign-in",
        ] {
            assert!(
                !looks_like_past_tense_receipt(s),
                "unexpected past-tense match for {s:?}",
            );
        }
    }

    // --- looks_like_insurance_statement ----------------------------------

    #[test]
    fn eob_subjects_match() {
        let cases = [
            ("Now Online: A new Explanation of Benefits is available", "Notifications@eDelivery.uhc.com"),
            ("Your EOB is ready", "notifications@aetna.com"),
            ("EOB summary", "noreply@cigna.com"),
            ("Benefits Statement", "noreply@bcbs.com"),
            ("New EOB notification", "notifications@humana.com"),
        ];
        for (subj, from) in cases {
            assert!(
                looks_like_insurance_statement(subj, from),
                "expected insurance match for subject={subj:?}",
            );
        }
    }

    #[test]
    fn insurer_sender_plus_benefits_subject() {
        // Sender is an insurer AND subject contains "benefits" word --
        // triggers even if no EOB-specific phrase is present.
        assert!(looks_like_insurance_statement(
            "Your benefits update",
            "notifications@edelivery.uhc.com"
        ));
    }

    #[test]
    fn non_insurance_subjects_dont_match() {
        let cases = [
            ("Your order shipped", "noreply@amazon.com"),
            ("Weekly newsletter", "news@substack.com"),
            ("Recruiter screen", "alex@alteryx.com"),
        ];
        for (subj, from) in cases {
            assert!(
                !looks_like_insurance_statement(subj, from),
                "unexpected insurance match for subject={subj:?} from={from:?}",
            );
        }
    }
}
