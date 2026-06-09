use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Utc};
use surrealdb::Surreal;
use surrealdb::engine::local::{self, SurrealKv};
use surrealdb::types::RecordId;
use tracing::info;

use crate::models::{Contribution, CrawlTask, Developer, Repository};

#[allow(dead_code)]
const STALE_AFTER: Duration = Duration::from_secs(24 * 3600);

pub struct AppDb {
    db: Surreal<local::Db>,
}

impl AppDb {
    pub async fn new(
        data_dir: &str,
        ns: &str,
        db_name: &str,
    ) -> anyhow::Result<Arc<Self>> {
        std::fs::create_dir_all(data_dir)?;
        let db: Surreal<local::Db> = Surreal::new::<SurrealKv>(data_dir).await?;
        db.use_ns(ns).use_db(db_name).await?;

        info!(data_dir, ns, db_name, "connected to SurrealDB");
        Ok(Arc::new(Self { db }))
    }

    pub async fn load_schema(&self) -> anyhow::Result<()> {
        let schema = include_str!("../schema.surql");
        self.db.query(schema).await?.check()?;
        info!("schema loaded");
        Ok(())
    }

    // ── Developer ── (used by the dormant dev pipeline; see crawl/dev.rs)

    #[allow(clippy::too_many_arguments, dead_code)]
    pub async fn upsert_developer(
        &self,
        github_id: &str,
        login: &str,
        name: Option<&str>,
        company: Option<&str>,
        bio: Option<&str>,
        email: Option<&str>,
        hireable: Option<bool>,
        blog: Option<&str>,
        location: Option<&str>,
        followers: u32,
        following: u32,
        public_repos: u32,
        created_at: DateTime<Utc>,
        updated_at: DateTime<Utc>,
        crawled_at: DateTime<Utc>,
    ) -> anyhow::Result<()> {
        let _: Option<Developer> = self
            .db
            .upsert(("developer", github_id))
            .content(Developer {
                github_id: github_id.to_string(),
                login: login.to_string(),
                name: name.map(|s| s.to_string()),
                company: company.map(|s| s.to_string()),
                bio: bio.map(|s| s.to_string()),
                email: email.map(|s| s.to_string()),
                hireable,
                blog: blog.map(|s| s.to_string()),
                location: location.map(|s| s.to_string()),
                followers,
                following,
                public_repos,
                created_at,
                updated_at,
                crawled_at,
            })
            .await?;
        Ok(())
    }

    #[allow(dead_code)]
    pub async fn get_developer_by_login(
        &self,
        login: &str,
    ) -> anyhow::Result<Option<Developer>> {
        let mut result = self
            .db
            .query("SELECT * FROM developer WHERE login = $login LIMIT 1")
            .bind(("login", login.to_string()))
            .await?;
        let devs: Vec<Developer> = result.take(0)?;
        Ok(devs.into_iter().next())
    }

    #[allow(dead_code)]
    pub fn is_fresh(crawled_at: DateTime<Utc>) -> bool {
        let age = Utc::now().signed_duration_since(crawled_at);
        age.to_std().unwrap_or(Duration::MAX) <= STALE_AFTER
    }

    // ── Repository ──

    pub async fn upsert_repository(&self, repo: &Repository) -> anyhow::Result<()> {
        let _: Option<Repository> = self
            .db
            .upsert(("repository", repo.github_id.as_str()))
            .content(repo.clone())
            .await?;
        Ok(())
    }

    // ── Contribution ──

    #[allow(dead_code)]
    pub async fn upsert_contribution(
        &self,
        developer_github_id: &str,
        repo_github_id: &str,
        role: &str,
        contributions: u32,
        crawled_at: DateTime<Utc>,
    ) -> anyhow::Result<()> {
        let record_id = format!("{}_{}", developer_github_id, repo_github_id);
        let _: Option<Contribution> = self
            .db
            .upsert(("contribution", record_id))
            .content(Contribution {
                developer: RecordId::new(
                    "developer",
                    developer_github_id.to_string(),
                ),
                repository: RecordId::new("repository", repo_github_id.to_string()),
                role: role.to_string(),
                contributions,
                crawled_at,
            })
            .await?;
        Ok(())
    }

    // ── Queue ──

    pub async fn enqueue_task(
        &self,
        kind: &str,
        dedupe_key: &str,
        payload: serde_json::Value,
    ) -> anyhow::Result<()> {
        let now = Utc::now();
        let result = self
            .db
            .query(
                "IF (SELECT VALUE id FROM crawl_task \
                     WHERE kind = $kind AND dedupe_key = $dedupe_key)[0] = NONE \
                 THEN \
                     CREATE crawl_task CONTENT { \
                         kind: $kind, \
                         dedupe_key: $dedupe_key, \
                         payload: $payload, \
                         status: 'pending', \
                         attempt: 0, \
                         claimed_at: NONE, \
                         last_error: NONE, \
                         created_at: $now, \
                         updated_at: $now \
                     } \
                 END",
            )
            .bind(("kind", kind.to_string()))
            .bind(("dedupe_key", dedupe_key.to_string()))
            .bind(("payload", serde_json::to_string(&payload)?))
            .bind(("now", now))
            .await?;
        result.check()?;
        Ok(())
    }

    pub async fn claim_next_task(&self) -> anyhow::Result<Option<CrawlTask>> {
        let now = Utc::now();
        let mut result = self
            .db
            .query(
                "UPDATE (SELECT VALUE id FROM crawl_task \
                         WHERE status = 'pending' LIMIT 1)
                 SET status = 'in_progress',
                     claimed_at = $now,
                     updated_at = $now,
                     attempt = attempt + 1
                 WHERE status = 'pending'
                 RETURN AFTER",
            )
            .bind(("now", now))
            .await?;
        let tasks: Vec<CrawlTask> = result.take(0)?;
        Ok(tasks.into_iter().next())
    }

    pub async fn mark_task_done(&self, id: &RecordId) -> anyhow::Result<()> {
        let now = Utc::now();
        let result = self
            .db
            .query(
                "UPDATE $id SET status = 'done', updated_at = $now, \
                 claimed_at = NONE",
            )
            .bind(("id", id.clone()))
            .bind(("now", now))
            .await?;
        result.check()?;
        Ok(())
    }

    pub async fn mark_task_failed(
        &self,
        id: &RecordId,
        err: &str,
    ) -> anyhow::Result<()> {
        let now = Utc::now();
        let result = self
            .db
            .query(
                "UPDATE $id SET status = 'failed', last_error = $err, \
                 updated_at = $now, claimed_at = NONE",
            )
            .bind(("id", id.clone()))
            .bind(("err", err.to_string()))
            .bind(("now", now))
            .await?;
        result.check()?;
        Ok(())
    }

    pub async fn requeue_stuck_in_progress(
        &self,
        older_than: Duration,
    ) -> anyhow::Result<u64> {
        let cutoff = Utc::now()
            - chrono::Duration::from_std(older_than)
                .unwrap_or(chrono::Duration::seconds(300));
        let mut result = self
            .db
            .query(
                "UPDATE crawl_task SET status = 'pending', \
                 updated_at = time::now(), claimed_at = NONE \
                 WHERE status = 'in_progress' AND claimed_at < $cutoff \
                 RETURN BEFORE",
            )
            .bind(("cutoff", cutoff))
            .await?;
        let rows: Vec<CrawlTask> = result.take(0)?;
        Ok(rows.len() as u64)
    }

    pub async fn pending_count(&self) -> anyhow::Result<u64> {
        count_table(&self.db, "crawl_task", Some("WHERE status = 'pending'")).await
    }

    pub async fn in_progress_count(&self) -> anyhow::Result<u64> {
        count_table(&self.db, "crawl_task", Some("WHERE status = 'in_progress'"))
            .await
    }

    // ── Stats ──

    pub async fn count_developers(&self) -> anyhow::Result<u64> {
        count_table(&self.db, "developer", None).await
    }

    pub async fn count_repositories(&self) -> anyhow::Result<u64> {
        count_table(&self.db, "repository", None).await
    }

    pub async fn count_contributions(&self) -> anyhow::Result<u64> {
        count_table(&self.db, "contribution", None).await
    }

    // ── List / query ──

    pub async fn list_developers(
        &self,
        limit: u32,
        sort: &str,
    ) -> anyhow::Result<Vec<Developer>> {
        let field = match sort {
            "followers" => "followers",
            "repos" => "public_repos",
            _ => "followers",
        };
        let mut result = self
            .db
            .query(format!(
                "SELECT * FROM developer ORDER BY {field} DESC LIMIT {limit}"
            ))
            .await?;
        let developers: Vec<Developer> = result.take(0)?;
        Ok(developers)
    }

    pub async fn run_query(
        &self,
        sql: &str,
    ) -> anyhow::Result<Vec<serde_json::Value>> {
        let mut response = self.db.query(sql).await?.check()?;
        let rows: Vec<serde_json::Value> = response.take(0)?;
        Ok(rows)
    }

    pub async fn list_repositories(
        &self,
        limit: u32,
        sort: &str,
    ) -> anyhow::Result<Vec<Repository>> {
        let field = match sort {
            "stars" => "stargazers_count",
            "forks" => "forks_count",
            _ => "stargazers_count",
        };
        let mut result = self
            .db
            .query(format!(
                "SELECT * FROM repository ORDER BY {field} DESC LIMIT {limit}"
            ))
            .await?;
        let repos: Vec<Repository> = result.take(0)?;
        Ok(repos)
    }
}

async fn count_table(
    db: &Surreal<local::Db>,
    table: &str,
    where_clause: Option<&str>,
) -> anyhow::Result<u64> {
    let where_part = where_clause.unwrap_or("");
    let query = format!("SELECT count() AS n FROM {table} {where_part} GROUP ALL");
    let mut result = db.query(query).await?;
    let n: Option<i64> = result.take("n")?;
    Ok(n.unwrap_or(0).max(0) as u64)
}
