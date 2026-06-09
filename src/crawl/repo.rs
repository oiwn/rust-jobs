use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::Duration;

use anyhow::Context as AnyhowContext;
use chrono::{DateTime, Utc};
use octocrab::{Octocrab, OctocrabBuilder};
use serde_json::{Value, json};
use tokio::task::JoinSet;
use tower::{Service, ServiceBuilder, ServiceExt};
use tracing::{info, warn};

use super::common::{gh_get, parse_iso_datetime, split_full_name};
use crate::db::AppDb;
use crate::models::{CrawlTask, Repository};

// ── request types ──

#[derive(Debug, Clone)]
pub enum GhRequest {
    FetchRepo { full_name: String },
}

// ── service ──

pub struct GhService {
    octocrab: Octocrab,
    db: Arc<AppDb>,
}

type BoxFut = Pin<Box<dyn Future<Output = anyhow::Result<()>> + Send>>;

impl Service<GhRequest> for GhService {
    type Response = ();
    type Error = anyhow::Error;
    type Future = BoxFut;

    fn poll_ready(
        &mut self,
        _cx: &mut Context<'_>,
    ) -> Poll<Result<(), Self::Error>> {
        Poll::Ready(Ok(()))
    }

    fn call(&mut self, req: GhRequest) -> Self::Future {
        let octocrab = self.octocrab.clone();
        let db = Arc::clone(&self.db);
        Box::pin(async move {
            match req {
                GhRequest::FetchRepo { full_name } => {
                    handle_fetch_repo(&octocrab, &db, &full_name).await
                }
            }
        })
    }
}

// ── topic dictionary ──

/// Hardcoded GitHub topics that broadly cover the Rust ecosystem.
/// Each topic becomes a `topic:<X> language:rust` search.
pub const TOPICS: &[&str] = &[
    "database",
    "web-framework",
    "cli",
    "parser",
    "compiler",
    "embedded",
    "async",
    "networking",
    "cryptography",
    "blockchain",
    "game-engine",
    "machine-learning",
    "gui",
    "wasm",
    "operating-system",
    "kernel",
    "http",
    "serialization",
    "tui",
    "graphics",
    "audio",
    "distributed-systems",
    "observability",
    "testing",
    "build-tool",
];

// ── orchestrator ──

pub async fn run_repos(
    token: &str,
    db: Arc<AppDb>,
    topic_filter: Option<&str>,
    max_per_topic: Option<u32>,
) -> anyhow::Result<()> {
    let octocrab = OctocrabBuilder::new()
        .personal_token(token.to_string())
        .build()
        .context("failed to build octocrab client")?;

    let svc = GhService {
        octocrab: octocrab.clone(),
        db: db.clone(),
    };
    let stack = ServiceBuilder::new()
        .buffer(64)
        .concurrency_limit(2)
        .rate_limit(4800, Duration::from_secs(3600))
        .service(svc);

    // 0. Recover any stuck in_progress from a previous crashed run
    let revived = db
        .requeue_stuck_in_progress(Duration::from_secs(300))
        .await?;
    if revived > 0 {
        info!(count = revived, "requeued stuck in_progress tasks");
    }

    // 1. Seed from topic searches (search bucket; bypasses Tower)
    let topics: Vec<&str> = match topic_filter {
        Some(t) => {
            if !TOPICS.contains(&t) {
                warn!(topic = t, "topic not in TOPICS dictionary (running anyway)");
            }
            vec![t]
        }
        None => TOPICS.to_vec(),
    };
    for topic in &topics {
        seed_topic(&octocrab, &db, topic, max_per_topic).await?;
    }
    let pending = db.pending_count().await?;
    info!(
        pending,
        topics_count = topics.len(),
        "post-seed pending tasks in queue"
    );

    // 2. Spawn workers and wait for the queue to drain
    let mut joinset = JoinSet::new();
    for i in 0..2 {
        let mut stack = stack.clone();
        let db = db.clone();
        joinset.spawn(async move {
            info!(worker = i, "started");
            loop {
                let task = match db.claim_next_task().await {
                    Ok(Some(t)) => t,
                    Ok(None) => {
                        let in_progress =
                            db.in_progress_count().await.unwrap_or(0);
                        let pending =
                            db.pending_count().await.unwrap_or(0);
                        if in_progress == 0 && pending == 0 {
                            info!(worker = i, "no work, exiting");
                            return;
                        }
                        tokio::time::sleep(Duration::from_millis(200))
                            .await;
                        continue;
                    }
                    Err(e) => {
                        warn!(worker = i, error = %e, "claim_next failed");
                        tokio::time::sleep(Duration::from_secs(1)).await;
                        continue;
                    }
                };

                let req = match parse_request(&task) {
                    Some(r) => r,
                    None => {
                        warn!(
                            worker = i,
                            kind = task.kind,
                            dedupe = task.dedupe_key,
                            "bad task payload"
                        );
                        let _ = db
                            .mark_task_failed(&task.id, "bad payload")
                            .await;
                        continue;
                    }
                };

                info!(
                    worker = i,
                    kind = task.kind,
                    dedupe = task.dedupe_key,
                    "processing"
                );

                let result = match stack.ready().await {
                    Ok(svc) => svc.call(req).await.map_err(|e| {
                        anyhow::anyhow!("service call failed: {e}")
                    }),
                    Err(e) => {
                        Err(anyhow::anyhow!("service unavailable: {e}"))
                    }
                };

                match result {
                    Ok(()) => {
                        if let Err(e) = db.mark_task_done(&task.id).await {
                            warn!(worker = i, error = %e, "mark_done failed");
                        }
                    }
                    Err(e) => {
                        warn!(worker = i, error = %e, kind = task.kind, "task failed");
                        let _ = db
                            .mark_task_failed(&task.id, &e.to_string())
                            .await;
                    }
                }
            }
        });
    }

    while let Some(r) = joinset.join_next().await {
        if let Err(e) = r {
            warn!(error = %e, "worker task panicked");
        }
    }

    // 3. Print stats
    let devs = db.count_developers().await?;
    let repos = db.count_repositories().await?;
    let contribs = db.count_contributions().await?;
    println!("developers:    {devs}");
    println!("repositories:  {repos}");
    println!("contributions: {contribs}");
    Ok(())
}

fn parse_request(task: &CrawlTask) -> Option<GhRequest> {
    let p: serde_json::Value = serde_json::from_str(&task.payload).ok()?;
    match task.kind.as_str() {
        "fetch_repo" => Some(GhRequest::FetchRepo {
            full_name: p.get("full_name")?.as_str()?.to_string(),
        }),
        _ => None,
    }
}

// ── seed ──

async fn seed_topic(
    octocrab: &Octocrab,
    db: &AppDb,
    topic: &str,
    max_repos: Option<u32>,
) -> anyhow::Result<()> {
    let query = format!("topic:{topic} language:rust");
    info!(topic, max_repos = ?max_repos, "searching repos");
    let cap = max_repos.map(|n| n as usize);
    let mut count = 0usize;
    let mut current_page = 1u8;
    loop {
        if let Some(c) = cap
            && count >= c
        {
            break;
        }
        let page = octocrab
            .search()
            .repositories(&query)
            .page(current_page)
            .per_page(100)
            .send()
            .await
            .context("search /search/repositories")?;
        if page.items.is_empty() {
            break;
        }
        for item in page.items {
            if let Some(c) = cap
                && count >= c
            {
                break;
            }
            if let Some(full_name) = item.full_name.as_deref() {
                db.enqueue_task(
                    "fetch_repo",
                    full_name,
                    json!({ "full_name": full_name }),
                )
                .await?;
                count += 1;
            }
        }
        current_page += 1;
        // Search bucket: 30/min, give it 2s/page headroom
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
    info!(topic, count, "seeded fetch_repo tasks for topic");
    Ok(())
}

// ── handlers ──

async fn handle_fetch_repo(
    octocrab: &Octocrab,
    db: &AppDb,
    full_name: &str,
) -> anyhow::Result<()> {
    let (owner, repo) = split_full_name(full_name)?;
    let value = gh_get(octocrab, &format!("/repos/{owner}/{repo}"))
        .await
        .context("GET /repos/{owner}/{repo}")?;

    let now = Utc::now();
    let repo_record = repository_from_value(&value, now).ok_or_else(|| {
        anyhow::anyhow!("missing required fields in repo {full_name}")
    })?;
    db.upsert_repository(&repo_record).await?;

    info!(repo = full_name, "fetched repository");
    Ok(())
}

/// Extract a typed `Repository` from a raw GitHub JSON value. Required
/// fields missing → returns `None`. `raw` is the serialized JSON of the
/// same value, stored alongside the typed columns so we can promote more
/// fields later without re-crawling.
fn repository_from_value(
    value: &Value,
    crawled_at: DateTime<Utc>,
) -> Option<Repository> {
    let github_id = value.get("id")?.as_u64()?.to_string();
    let name = value.get("name")?.as_str()?.to_string();
    let full_name = value.get("full_name")?.as_str()?.to_string();
    let owner = value.get("owner")?;
    let owner_login = owner.get("login")?.as_str()?.to_string();
    let owner_type = owner.get("type")?.as_str()?.to_string();

    let language = value
        .get("language")
        .and_then(|v| v.as_str())
        .map(String::from);
    let homepage = value
        .get("homepage")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(String::from);
    let license_spdx_id = value
        .get("license")
        .and_then(|l| l.get("spdx_id"))
        .and_then(|v| v.as_str())
        .map(String::from);
    let topics = value
        .get("topics")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|t| t.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default();
    let description = value
        .get("description")
        .and_then(|v| v.as_str())
        .map(String::from);

    let archived = value
        .get("archived")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let fork = value.get("fork").and_then(|v| v.as_bool()).unwrap_or(false);
    let size = value.get("size").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
    let stargazers_count = value
        .get("stargazers_count")
        .and_then(|v| v.as_u64())
        .unwrap_or(0) as u32;
    let forks_count = value
        .get("forks_count")
        .and_then(|v| v.as_u64())
        .unwrap_or(0) as u32;
    let open_issues = value
        .get("open_issues")
        .and_then(|v| v.as_u64())
        .unwrap_or(0) as u32;
    let watchers =
        value.get("watchers").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
    let network_count = value
        .get("network_count")
        .and_then(|v| v.as_u64())
        .unwrap_or(0) as u32;

    let created_at = parse_iso_datetime(value, "created_at").unwrap_or(crawled_at);
    let updated_at = parse_iso_datetime(value, "updated_at").unwrap_or(crawled_at);
    let pushed_at = parse_iso_datetime(value, "pushed_at").unwrap_or(crawled_at);

    let raw = serde_json::to_string(value).unwrap_or_default();

    Some(Repository {
        github_id,
        name,
        full_name,
        owner_login,
        owner_type,
        homepage,
        license_spdx_id,
        language,
        topics,
        description,
        archived,
        fork,
        size,
        stargazers_count,
        forks_count,
        open_issues,
        watchers,
        network_count,
        created_at,
        updated_at,
        pushed_at,
        crawled_at,
        raw,
    })
}
