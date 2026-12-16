//! the deepseek models Fade talks through: what each costs, what each can
//! see, and one request to one of them.
//!
//! Fade chats through the big model (`deepseek-v4-pro`) since 12-15: on
//! flash he read a crashed player class as "a mob's options", proposed a
//! config change from 5 to 5 and removed five mods on guesses in one evening
//! (Aged r37 to r49). the small jobs around the chat (the running summary, a
//! thread's name, reading a screenshot) stay on flash: they need no judgment,
//! and flash is the only one of the two that reads images.
//!
//! prices are deepseek's list prices in dollars per million tokens at peak
//! (api-docs.deepseek.com/quick_start/pricing, read 2026-12-15); off-peak is
//! half. a model this table has never heard of is priced as the dearest one
//! it knows, so the daily cap can only ever stop too early, never too late.

use chrono::{Datelike, Timelike, Utc};
use serde_json::{json, Value};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ModelFacts {
    pub cache_hit: f64,
    pub cache_miss: f64,
    pub output: f64,
    /// whether a picture part in a message is something it can look at
    pub reads_images: bool,
}

const FLASH: ModelFacts = ModelFacts { cache_hit: 0.006, cache_miss: 0.30, output: 1.20, reads_images: true };
const PRO: ModelFacts = ModelFacts { cache_hit: 0.044, cache_miss: 1.32, output: 3.96, reads_images: false };

pub fn facts(model: &str) -> ModelFacts {
    if model.contains("flash") {
        return FLASH;
    }
    PRO
}

/// deepseek bills half price outside 01-04 and 06-10 utc on weekdays
pub fn is_peak(moment: chrono::DateTime<Utc>) -> bool {
    let weekday = moment.weekday().number_from_monday() <= 5;
    let hour = moment.hour();
    weekday && ((1..4).contains(&hour) || (6..10).contains(&hour))
}

/// tokens one request used, as deepseek reports them
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Usage {
    pub cache_hit: u64,
    pub cache_miss: u64,
    pub output: u64,
}

impl Usage {
    pub fn cost_usd(&self, model: &str, peak: bool) -> f64 {
        let price = facts(model);
        let dollars = (self.cache_hit as f64 * price.cache_hit + self.cache_miss as f64 * price.cache_miss + self.output as f64 * price.output) / 1_000_000.0;
        if peak { dollars } else { dollars / 2.0 }
    }

    pub fn cost_now(&self, model: &str) -> f64 {
        self.cost_usd(model, is_peak(Utc::now()))
    }

    fn read(answer: &Value) -> Self {
        let usage = &answer["usage"];
        Usage {
            cache_hit: usage["prompt_cache_hit_tokens"].as_u64().unwrap_or(0),
            cache_miss: usage["prompt_cache_miss_tokens"].as_u64().unwrap_or(usage["prompt_tokens"].as_u64().unwrap_or(0)),
            output: usage["completion_tokens"].as_u64().unwrap_or(0),
        }
    }
}

const ENDPOINT: &str = "https://api.deepseek.com/chat/completions";
/// the big model answers a 40k-token conversation in well under this
const REQUEST_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(120);

pub struct Request<'a> {
    pub model: &'a str,
    pub messages: &'a [Value],
    /// tool definitions; None sends none at all, so the model has to answer in words
    pub tools: Option<&'a Value>,
    pub max_tokens: u32,
}

pub struct Reply {
    pub message: Value,
    pub usage: Usage,
}

/// one chat completion, thinking off: Fade's replies are short and his evidence comes from tools
pub async fn complete(http: &reqwest::Client, key: &str, request: Request<'_>) -> anyhow::Result<Reply> {
    let mut body = json!({
        "model": request.model,
        "thinking": { "type": "disabled" },
        "max_tokens": request.max_tokens,
        "messages": request.messages,
    });
    if let Some(tools) = request.tools {
        body["tools"] = tools.clone();
        body["tool_choice"] = json!("auto");
    }
    // a request that never got an answer (a dropped connection) is sent once more; an answer, even an error, never is
    let send = || http.post(ENDPOINT).bearer_auth(key).json(&body).timeout(REQUEST_TIMEOUT).send();
    let response = match send().await {
        Ok(response) => response,
        Err(error) if error.is_connect() || error.is_request() => {
            tracing::warn!(%error, "deepseek did not answer; asking once more");
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            send().await?
        }
        Err(error) => return Err(error.into()),
    };
    let status = response.status();
    let answer: Value = response.json().await?;
    if !status.is_success() {
        anyhow::bail!("deepseek said {status}: {}", answer["error"]["message"].as_str().unwrap_or("no reason given"));
    }
    Ok(Reply { message: answer["choices"][0]["message"].clone(), usage: Usage::read(&answer) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn peak_hours_follow_deepseeks_published_windows() {
        // wednesday 2026-12-02
        assert!(is_peak(Utc.with_ymd_and_hms(2026, 12, 2, 7, 30, 0).unwrap()));
        assert!(is_peak(Utc.with_ymd_and_hms(2026, 12, 2, 1, 0, 0).unwrap()));
        assert!(!is_peak(Utc.with_ymd_and_hms(2026, 12, 2, 4, 0, 0).unwrap()));
        assert!(!is_peak(Utc.with_ymd_and_hms(2026, 12, 2, 12, 0, 0).unwrap()));
        // saturday is off-peak all day
        assert!(!is_peak(Utc.with_ymd_and_hms(2026, 12, 5, 7, 30, 0).unwrap()));
    }

    #[test]
    fn each_model_is_billed_at_its_own_price() {
        let usage = Usage { cache_hit: 0, cache_miss: 8000, output: 500 };
        assert!((usage.cost_usd("deepseek-flash", true) - 0.003).abs() < 1e-9);
        assert!((usage.cost_usd("deepseek-flash", false) - 0.0015).abs() < 1e-9);
        // 8000 * 1.32 + 500 * 3.96, per million
        assert!((usage.cost_usd("deepseek-v4-pro", true) - 0.01254).abs() < 1e-9);
        assert!(Usage { cache_hit: 8000, ..Default::default() }.cost_usd("deepseek-v4-pro", true) < 0.0004, "cached context stays cheap");
    }

    #[test]
    fn an_unknown_model_is_priced_as_the_dearest_and_assumed_blind() {
        assert_eq!(facts("deepseek-v9-ultra"), PRO);
        assert!(facts("deepseek-flash").reads_images);
        assert!(!facts("deepseek-v4-pro").reads_images);
    }
}
