use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use surrealdb::types::{RecordId, SurrealValue};

pub mod repository;
pub use repository::Repository;

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
pub struct Developer {
    pub github_id: String,
    pub login: String,
    pub name: Option<String>,
    pub company: Option<String>,
    pub bio: Option<String>,
    pub email: Option<String>,
    pub hireable: Option<bool>,
    pub blog: Option<String>,
    pub location: Option<String>,
    pub followers: u32,
    pub following: u32,
    pub public_repos: u32,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub crawled_at: DateTime<Utc>,
}

#[allow(dead_code)] // used by the dormant dev pipeline; see crawl/dev.rs
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
pub struct Contribution {
    pub developer: RecordId,
    pub repository: RecordId,
    pub role: String,
    pub contributions: u32,
    pub crawled_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
pub struct CrawlTask {
    pub id: RecordId,
    pub kind: String,
    pub dedupe_key: String,
    pub payload: String,
    pub status: String,
    pub attempt: u32,
    pub claimed_at: Option<DateTime<Utc>>,
    pub last_error: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}
