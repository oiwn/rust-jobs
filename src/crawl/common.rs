use std::time::Duration;

use chrono::{DateTime, Utc};
use octocrab::Octocrab;
use serde_json::Value;
use tracing::warn;

/// Threshold below which we proactively sleep until the rate-limit
/// reset, instead of risking the next call landing on a 403.
pub const RATE_LIMIT_FLOOR: u32 = 50;

/// Issue a GET against the GitHub API via octocrab's raw HTTP path,
/// inspect `x-ratelimit-remaining` / `x-ratelimit-reset` on the response,
/// and sleep until reset if remaining has fallen below `RATE_LIMIT_FLOOR`.
/// Returns the response body parsed as `serde_json::Value`.
pub async fn gh_get(octocrab: &Octocrab, path: &str) -> anyhow::Result<Value> {
    let resp = octocrab._get(path.to_string()).await?;
    let headers = resp.headers().clone();

    let remaining = headers
        .get("x-ratelimit-remaining")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse::<u32>().ok());
    let reset = headers
        .get("x-ratelimit-reset")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse::<i64>().ok());

    if let (Some(rem), Some(reset_epoch)) = (remaining, reset)
        && rem < RATE_LIMIT_FLOOR
    {
        let now = Utc::now().timestamp();
        let wait = (reset_epoch - now + 1).max(0) as u64;
        warn!(
            remaining = rem,
            wait_seconds = wait,
            "rate-limit near floor; sleeping until reset"
        );
        tokio::time::sleep(Duration::from_secs(wait)).await;
    }

    let body = octocrab.body_to_string(resp).await?;
    Ok(serde_json::from_str(&body)?)
}

pub fn split_full_name(full_name: &str) -> anyhow::Result<(&str, &str)> {
    full_name
        .split_once('/')
        .ok_or_else(|| anyhow::anyhow!("invalid full_name: {}", full_name))
}

pub fn parse_iso_datetime(value: &Value, field: &str) -> Option<DateTime<Utc>> {
    let s = value.get(field)?.as_str()?;
    DateTime::parse_from_rfc3339(s)
        .ok()
        .map(|d| d.with_timezone(&Utc))
}
