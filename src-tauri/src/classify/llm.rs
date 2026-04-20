//! Ollama-backed classifier + summariser. Runs against a local Ollama
//! instance at `http://127.0.0.1:11434`. The prompt asks the model to return
//! strict JSON conforming to [`super::Classification`].

use super::{Classification, Label, Summarizer};
use crate::gmail::client::RawMessage;
use serde::Deserialize;

const DEFAULT_ENDPOINT: &str = "http://127.0.0.1:11434";
const DEFAULT_MODEL: &str = "llama3.1:8b-instruct-q4_K_M";

pub struct OllamaSummarizer {
    endpoint: String,
    model: String,
    http: reqwest::Client,
}

impl Default for OllamaSummarizer {
    fn default() -> Self {
        Self {
            endpoint: DEFAULT_ENDPOINT.into(),
            model: DEFAULT_MODEL.into(),
            http: reqwest::Client::new(),
        }
    }
}

#[derive(Deserialize)]
struct LlmPayload {
    label: String,
    tldr: Option<String>,
    importance: u8,
}

impl Summarizer for OllamaSummarizer {
    async fn classify(&self, msg: &RawMessage) -> anyhow::Result<Classification> {
        let prompt = build_prompt(msg);
        let url = format!("{}/api/generate", self.endpoint);
        let body = serde_json::json!({
            "model": self.model,
            "prompt": prompt,
            "stream": false,
            "format": "json",
        });
        let resp: serde_json::Value = self.http.post(&url).json(&body).send().await?.json().await?;
        let raw = resp["response"]
            .as_str()
            .ok_or_else(|| anyhow::anyhow!("ollama returned no response field"))?;
        let parsed: LlmPayload = serde_json::from_str(raw)?;
        Ok(Classification {
            label: parse_label(&parsed.label),
            tldr: parsed.tldr,
            importance: parsed.importance.min(100),
        })
    }
}

impl OllamaSummarizer {
    /// Reduce a product title to 1-3 everyday words ("pimple stickers",
    /// "red ginseng", "water bottle"). Used to annotate Amazon calendar
    /// events with a friendly category next to the full SKU name.
    pub async fn product_category(&self, title: &str) -> anyhow::Result<Option<String>> {
        let prompt = format!(
            "Reduce this product title to 1-3 everyday words -- what \
             you'd call it in conversation. Lowercase unless it's a brand \
             word. No quotes, no period, no prefix like \"it's\". Reply \
             with ONLY the short phrase.\n\
             \n\
             Examples:\n\
             - Mighty Patch Original Hydrocolloid Acne Patches -> pimple stickers\n\
             - Pocheon Korean Red Ginseng Extract 300g(10.6oz) -> red ginseng\n\
             - Kotex U by Tampons Super Absorbency 36 ct -> tampons\n\
             - Anker USB-C Hub 7-in-1 Dongle -> USB hub\n\
             - Hydro Flask 32oz Wide Mouth Insulated Water Bottle -> water bottle\n\
             - Apple AirPods Pro (2nd Generation) -> airpods\n\
             - Lodge 10.25-inch Cast Iron Skillet Pre-Seasoned -> cast iron pan\n\
             \n\
             Title: {title}"
        );
        let url = format!("{}/api/generate", self.endpoint);
        let body = serde_json::json!({
            "model": self.model,
            "prompt": prompt,
            "stream": false,
        });
        let resp: serde_json::Value =
            self.http.post(&url).json(&body).send().await?.json().await?;
        let raw = resp["response"].as_str().map(|s| s.trim().to_string());
        // Keep only short, clean output; reject "I don't know" / multi-
        // sentence replies from the model.
        Ok(raw.and_then(|s| {
            let s = s.trim_matches(|c: char| c == '"' || c == '.' || c == '\'').trim();
            if s.is_empty() || s.len() > 40 || s.contains('\n') || s.contains('.') {
                None
            } else {
                Some(s.to_string())
            }
        }))
    }

    /// Generate a 1–3 sentence plain-prose summary for messages that the
    /// rules classifier labeled without an LLM call. Returns None when the
    /// model produces an empty string (rather than forcing the caller to
    /// treat whitespace as a real TL;DR).
    pub async fn summarize(&self, msg: &RawMessage) -> anyhow::Result<Option<String>> {
        let prompt = format!(
            "Summarize this email as one casual sentence, like you're \
             telling a friend what just came in. ONE short sentence. Skip \
             corporate language. No preamble. No \"the email says\" / \
             \"this message\". No quotes. Do not repeat the subject verbatim.\n\
             \n\
             If it's an order or delivery, name the specific item in \
             everyday language -- what you'd actually call it in conversation, \
             NOT the full product title. Translate brand / scientific names \
             to their common-use noun:\n\
             - \"Mighty Patch Original\" -> \"pimple stickers\"\n\
             - \"Pocheon Korean Red Ginseng Extract\" -> \"red ginseng\"\n\
             - \"Kotex U by Tampons\" -> \"tampons\"\n\
             - \"Anker USB-C Hub 7-in-1\" -> \"USB hub\"\n\
             - \"Hydro Flask 32oz Wide Mouth\" -> \"water bottle\"\n\
             \n\
             For Amazon-style shipping mail, describe it in terms of \
             when the package reaches YOU, not when Amazon ships it. The \
             date in the body labeled \"Arriving\" / \"Estimated arrival\" \
             / \"Delivery\" is the arrival date -- that's what matters. \
             Never say \"ships Wednesday\" or \"shipping out Wednesday\" \
             when the body actually says the package ARRIVES Wednesday.\n\
             \n\
             Good examples (match this tone AND this specificity):\n\
             - Your red ginseng arrives Wednesday.\n\
             - Your pimple stickers arrive Monday.\n\
             - Your tampons arrived.\n\
             - Your USB hub is on the way, arrives Friday.\n\
             - Alteryx wants to schedule an interview.\n\
             - Your $42 Spotify bill is due Friday.\n\
             - Mom wants to know what time dinner is.\n\
             - Chase security alert: new device signed in.\n\
             \n\
             Bad -> Good for Amazon mail:\n\
             - Bad: \"Your red ginseng is shipping out Wednesday.\"\n\
               Good: \"Your red ginseng arrives Wednesday.\"\n\
             - Bad: \"Amazon shipped your tampons today.\"\n\
               Good: \"Your tampons are on the way.\"\n\
             \n\
             From: {from}\n\
             Subject: {subject}\n\
             \n\
             Body:\n{body}",
            from = msg.from,
            subject = msg.subject,
            body = truncate(&msg.body_plain, 4000),
        );
        let url = format!("{}/api/generate", self.endpoint);
        let body = serde_json::json!({
            "model": self.model,
            "prompt": prompt,
            "stream": false,
        });
        let resp: serde_json::Value =
            self.http.post(&url).json(&body).send().await?.json().await?;
        let text = resp["response"].as_str().map(|s| s.trim().to_string());
        Ok(text.filter(|s| !s.is_empty()))
    }
}

fn parse_label(s: &str) -> Label {
    match s.to_ascii_lowercase().as_str() {
        "respond" => Label::Respond,
        "important" => Label::Important,
        "archive" => Label::Archive,
        _ => Label::Other,
    }
}

fn build_prompt(msg: &RawMessage) -> String {
    format!(
        "Classify this email into exactly one of four labels. The key test \
         for `respond` is: is a HUMAN (or a time-boxed unpaid obligation) \
         waiting on YOU to reply or take concrete action that only you can take?\n\
         \n\
         - respond: YOU (the recipient) must reply or act. Real examples:\n\
             * A recruiter asks for a time / availability / schedule.\n\
             * A recruiter or hiring manager asks a follow-up question, \
               requests documents, proposes an interview, extends an \
               offer, or asks for a decision.\n\
             * A person asks you a question expecting an answer.\n\
             * An unpaid invoice with a due date.\n\
             * A document needs your signature.\n\
           A personalized greeting (\"Hi Quocbinh,\") or a call-to-action \
           verb (\"claim\", \"continue\", \"check in\", \"get started\") \
           does NOT make something respond. Marketing emails ALWAYS use \
           first names and action verbs — that is not a real ask.\n\
           Also: a generic application-received acknowledgment \
           (\"thanks for applying, we'll be in touch\" / \"your \
           application is under review\" / \"we'll reach out if there's \
           a fit\") is NOT respond — no one is waiting on you. Only when \
           a real human (recruiter, hiring manager) writes back with a \
           specific ask or next step does a job thread become respond.\n\
           \n\
           HARD RULE: If the From address is a no-reply / system \
           mailbox (contains any of: \"noreply\", \"no-reply\", \
           \"donotreply\", \"do-not-reply\", \"purchase-noreply\", \
           \"notifications@\", \"automated\", \"mailer-daemon\", \
           \"billing@\", \"receipts@\", \"invoice@\"), the label is \
           NEVER respond. Pick important (security alert / account \
           notice), archive (invoice / receipt / shipping / past-tense \
           transaction), or other (marketing / promotional). These are \
           system-generated messages — no human is reading replies.\n\
         \n\
         - important: informational but worth knowing, no human is waiting \
           on a reply. Security alerts, MFA / one-time / verification / \
           access codes, application confirmations, account notices, \
           policy updates, lease/legal notices, shipping updates, \
           two-factor login prompts. Anything that says \"do not reply\" \
           or \"no action needed\" or is a system-generated notice → \
           important (or archive if it's purely historical).\n\
         \n\
         - archive: past-tense transaction records. Paid invoices, order \
           confirmations, delivery receipts, subscription charges.\n\
         \n\
         - other: newsletters, promotions, bulk mail, marketing, product \
           announcements, drip campaigns, \"claim your free X\", \
           \"continue where you left off\", \"check in on your \
           benefits\", \"your personalized offer\", test messages that \
           don't ask anything.\n\
         \n\
         NEGATIVE EXAMPLES — these are NOT respond:\n\
         * \"Quocbinh, claim your Thrive Kit today\" (marketing from \
           health program) → other\n\
         * \"Check in on your Personal Benefits Snapshot\" (insurer \
           marketing) → other\n\
         * \"Continue where you left off at no-cost\" (program \
           re-engagement blast) → other\n\
         * \"Thank you for applying to 1Password!\" (application \
           acknowledgment, no action needed) → important (or archive if \
           the application is already decided)\n\
         * \"Your application is under review, we'll be in touch\" → \
           important (not respond — no human is waiting on you)\n\
         * \"Invoice Receipt\" / \"You just got billed $X for a \
           subscription\" from purchase-noreply@twitch.tv (or any \
           *-noreply / billing / receipts sender) → archive (past-tense \
           transaction, system-generated)\n\
         * \"Now Online: A new Explanation of Benefits is available\" / \
           \"Your EOB is ready\" / any health-insurance portal \
           notification from an *.uhc.com / Aetna / Cigna / BCBS \
           notifications mailbox → archive. These are routine record \
           pointers (\"your statement is online\"), not action items, \
           and they're NOT \"important\" — they're historical.\n\
         * Health-benefit marketing (\"Claim your Virta Health benefit\", \
           \"Access free, personalized nutrition support\", \"Virta and \
           [employer] are here to help\") → other. These are wellness \
           program promos, not medical notices.\n\
         * An email whose body literally tells you it does not need a \
           reply / is automated → never respond, regardless of wording \
           like \"urgent\" in the subject\n\
         \n\
         POSITIVE EXAMPLES — these ARE respond:\n\
         * \"Hi, are you available Thursday at 2pm for a phone screen?\" \
           (recruiter scheduling) → respond\n\
         * \"Can you send your portfolio / resume / references?\" → \
           respond\n\
         * \"We'd like to move you to the next round — please confirm\" → \
           respond\n\
         * \"We'd like to extend an offer. Please review attached\" → \
           respond\n\
         * \"Multifactor authentication access code\" / \"Your \
           verification code is 123456\" / \"Sign-in code\" → important \
           (one-time codes are never respond)\n\
         * \"Your Amazon order shipped\" → archive\n\
         * \"Welcome to Service X\" / onboarding drip → other\n\
         \n\
         TLDR STYLE — this matters. The `tldr` field must read like you're \
         telling a friend what just came in. ONE short casual sentence. \
         Rules:\n\
         - Refer to the RECIPIENT as \"you\" / \"your\", never by name. \
           The person reading this IS the recipient; using their name is \
           jarring.\n\
         - Refer to the SENDER by first name (or the company) when it's a \
           real human (\"Amal\", \"Alteryx\", \"Mom\"). Skip titles like \
           \"the recruiter\" / \"a hiring manager\" when you have a name.\n\
         - Active voice, present tense. Direct.\n\
         - NO corporate jargon, NO \"regarding\" / \"pertaining to\" / \
           \"in reference to\" / \"expected to\" / \"kindly\". NO \
           preamble like \"The email is\" / \"This message\".\n\
         - Do not restate the subject verbatim.\n\
         \n\
         Bad -> Good tldr rewrites:\n\
         * Bad: \"Ben is expected to respond to Alteryx's coordinator, \
           Amal Vinod, regarding scheduling a first-round interview.\"\n\
           Good: \"Amal wants to schedule your first-round interview.\"\n\
         * Bad: \"Recruiter Amal needs Ben to confirm attendance at a \
           virtual interview for Software Engineer role.\"\n\
           Good: \"Amal needs you to confirm the virtual interview.\"\n\
         * Bad: \"A recruiter at Costar is discussing a software \
           engineering opportunity with you.\"\n\
           Good: \"Costar wants to talk about a software engineering \
           role.\"\n\
         * Bad: \"The recruiter is asking for your availability for a \
           phone interview and wants to confirm if the position works \
           for you.\"\n\
           Good: \"Costar wants your availability for a phone screen.\"\n\
         * Bad: \"The sender is asking for an immediate response from \
           the recipient.\"\n\
           Good: \"Mom wants an answer now.\" (or whatever the ask is)\n\
         \n\
         Respond as strict JSON with keys `label` (one of: respond, \
         important, archive, other), `tldr` (string following the style \
         rules above), and `importance` (0-100 integer).\n\
         \n\
         From: {from}\n\
         Subject: {subject}\n\
         \n\
         Body:\n{body}",
        from = msg.from,
        subject = msg.subject,
        body = truncate(&msg.body_plain, 4000),
    )
}

fn truncate(s: &str, max: usize) -> &str {
    if s.len() <= max {
        s
    } else {
        &s[..max]
    }
}
