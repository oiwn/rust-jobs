use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
pub struct Repository {
    pub github_id: String,
    pub name: String,
    pub full_name: String,
    pub owner_login: String,
    pub owner_type: String,
    pub homepage: Option<String>,
    pub license_spdx_id: Option<String>,
    pub language: Option<String>,
    pub topics: Vec<String>,
    pub description: Option<String>,
    pub archived: bool,
    pub fork: bool,
    pub size: u32,
    pub stargazers_count: u32,
    pub forks_count: u32,
    pub open_issues: u32,
    pub watchers: u32,
    pub network_count: u32,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub pushed_at: DateTime<Utc>,
    pub crawled_at: DateTime<Utc>,
    pub raw: String,
}
