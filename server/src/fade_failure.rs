//! what broke when Fade could not answer, in words a person can act on.
//!
//! before 12-19 every failure was "my ghost brain fizzled": two days of
//! deepseek refusing Aged's thread (400, a tool call with no answer) looked
//! exactly like an empty wallet, to her and to whoever debugged it. now a
//! failed turn carries a `Failure`: a kind the app can branch on, one plain
//! sentence that says what happened, and the raw error behind a details tap.
//!
//! the log keeps the raw error (`fade_messages.error`), so a chat read back
//! later says the same sentence: `from_logged` reads it from that text.

use regex::Regex;
use serde::Serialize;

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Failure {
    /// refused, no_credit, bad_key, rate_limited, deepseek_error, timeout, unreachable, over_cap, off, crashed, picture
    pub kind: String,
    /// the raw error, for the details toggle
    pub detail: String,
}

impl Failure {
    pub fn new(kind: &str, detail: impl Into<String>) -> Self {
        Failure { kind: kind.into(), detail: detail.into() }
    }

    /// the one sentence a person reads
    pub fn sentence(&self) -> String {
        let reason = deepseek_reason(&self.detail);
        let status = deepseek_status(&self.detail).map(|code| code.to_string()).unwrap_or_default();
        match self.kind.as_str() {
            "refused" => format!("DeepSeek refused the request ({status}): {}.", reason.unwrap_or("no reason given").trim_end_matches('.')),
            "no_credit" => "DeepSeek says the account is out of credit (402). Top it up on platform.deepseek.com.".into(),
            "bad_key" => "DeepSeek rejected the API key (401). The key in FADEDCRAFT_AI_KEY_FILE needs replacing.".into(),
            "rate_limited" => "DeepSeek is limiting requests right now (429). Try again in a minute.".into(),
            "deepseek_error" => format!("DeepSeek had an error on its side ({status}). Try again in a minute."),
            "timeout" => "DeepSeek did not answer within 2 minutes. Try again; if it keeps happening, DeepSeek is slow today.".into(),
            "unreachable" => "I couldn't reach DeepSeek: the network from the rack to api.deepseek.com failed.".into(),
            "over_cap" => format!("I hit today's spending limit ({}). I can answer again after midnight UTC.", self.detail),
            "off" => "The AI assistant is switched off in Settings.".into(),
            "crashed" => "Something inside fadedcraft crashed during that answer. Ask again; the details say where.".into(),
            "picture" => format!("I couldn't read that picture: {}.", self.detail),
            _ => format!("Something went wrong: {}", self.detail),
        }
    }
}

fn deepseek_status(raw: &str) -> Option<u16> {
    Regex::new(r"deepseek said (\d{3})").expect("pattern").captures(raw).and_then(|found| found[1].parse().ok())
}

fn deepseek_reason(raw: &str) -> Option<&str> {
    let at = raw.find("deepseek said ")?;
    raw[at..].split_once(": ").map(|(_, reason)| reason)
}

/// a failed request to the model, from its error text (`{:#}`, so the cause chain is in it)
pub fn classify(raw: &str) -> Failure {
    let lower = raw.to_lowercase();
    let kind = match deepseek_status(raw) {
        Some(402) => "no_credit",
        Some(401) => "bad_key",
        Some(429) => "rate_limited",
        Some(code) if code >= 500 => "deepseek_error",
        Some(_) => "refused",
        None if lower.contains("timed out") || lower.contains("timeout") => "timeout",
        None if lower.contains("connect") || lower.contains("dns") || lower.contains("error sending request") => "unreachable",
        None => "crashed",
    };
    Failure::new(kind, raw)
}

/// the failure a logged error row stands for, for a chat read back from the log
pub fn from_logged(raw: &str) -> Failure {
    classify(raw)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_twelve_seventeen_outage_says_deepseek_refused_and_why() {
        // the exact error Aged's thread got on every message from 12-17 to 12-19
        let raw = "deepseek said 400 Bad Request: An assistant message with 'tool_calls' must be followed by tool messages responding to each 'tool_call_id'. (insufficient tool messages following tool_calls message)";
        let failure = classify(raw);
        assert_eq!(failure.kind, "refused");
        let sentence = failure.sentence();
        assert!(sentence.starts_with("DeepSeek refused the request (400): An assistant message"), "{sentence}");
        assert!(!sentence.to_lowercase().contains("ghost"), "{sentence}");
    }

    #[test]
    fn each_failure_class_has_its_own_sentence() {
        let cases = [
            ("deepseek said 402 Payment Required: Insufficient Balance", "no_credit", "out of credit"),
            ("deepseek said 401 Unauthorized: Authentication Fails", "bad_key", "API key"),
            ("deepseek said 429 Too Many Requests: Rate limit reached", "rate_limited", "(429)"),
            ("deepseek said 503 Service Unavailable: Server overloaded", "deepseek_error", "(503)"),
            ("error sending request for url (https://api.deepseek.com/chat/completions): operation timed out", "timeout", "2 minutes"),
            ("error sending request for url (https://api.deepseek.com/chat/completions): client error (Connect): dns error", "unreachable", "network"),
        ];
        for (raw, kind, words) in cases {
            let failure = classify(raw);
            assert_eq!(failure.kind, kind, "{raw}");
            assert!(failure.sentence().contains(words), "{} lacks {words}", failure.sentence());
            assert_eq!(failure.detail, raw, "the raw error stays one tap away");
        }
        assert!(Failure::new("over_cap", "$5.00").sentence().contains("$5.00"));
    }
}
