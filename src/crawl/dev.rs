//! Dormant contributor / user / user-repos pipeline.
//!
//! Excluded from the build via the never-true `cfg(any())` below. The
//! contributor crawl was removed from the active task graph in the
//! `repos`-only collection phase; revive this file by removing the cfg
//! attr and re-wiring the queue dispatcher in `repo.rs` (add the
//! variants back to `GhRequest` and the arms back to `parse_request`).
//!
//! Type-checking is skipped while the cfg is false, so this code is
//! preserved as a structural reference but won't catch upstream drift
//! until it's switched back on.
#![cfg(any())]

use anyhow::Context as AnyhowContext;
use chrono::Utc;
use octocrab::Octocrab;
use serde_json::json;
use tracing::{info, warn};

use super::common::split_full_name;
use crate::db::AppDb;

// Variants that used to live in `repo::GhRequest`. When reviving, either
// merge these back into the active enum or split into a dedicated DevRequest.
pub enum DevRequest {
    FetchContributors {
        full_name: String,
        repo_id: String,
    },
    FetchUser {
        login: String,
        source_repo_id: String,
        contributions: u32,
    },
    FetchUserRepos {
        login: String,
        developer_id: String,
    },
}

async fn handle_fetch_contributors(
    octocrab: &Octocrab,
    db: &AppDb,
    full_name: &str,
    repo_id: &str,
) -> anyhow::Result<()> {
    let (owner, repo) = split_full_name(full_name)?;
    let page: octocrab::Page<octocrab::models::Contributor> = octocrab
        .repos(owner, repo)
        .list_contributors()
        .per_page(30)
        .send()
        .await
        .context("GET /repos/{owner}/{repo}/contributors")?;

    for c in page.items {
        let login = c.author.login.clone();
        let contributions = c.contributions;
        let dedupe = format!("{login}:{repo_id}");
        db.enqueue_task(
            "fetch_user",
            &dedupe,
            json!({
                "login": login,
                "source_repo_id": repo_id,
                "contributions": contributions,
            }),
        )
        .await?;
    }
    Ok(())
}

async fn handle_fetch_user(
    octocrab: &Octocrab,
    db: &AppDb,
    login: &str,
    source_repo_id: &str,
    contributions: u32,
) -> anyhow::Result<()> {
    let now = Utc::now();

    // dedup gate: if we already have a fresh profile, skip the API call
    if let Some(existing) = db.get_developer_by_login(login).await?
        && AppDb::is_fresh(existing.crawled_at)
    {
        db.upsert_contribution(
            &existing.github_id,
            source_repo_id,
            "contributor",
            contributions,
            now,
        )
        .await?;
        return Ok(());
    }

    let profile = octocrab
        .users(login)
        .profile()
        .await
        .context("GET /users/{login}")?;
    let github_id = profile.id.to_string();

    db.upsert_developer(
        &github_id,
        &profile.login,
        profile.name.as_deref(),
        profile.company.as_deref(),
        profile.bio.as_deref(),
        profile.email.as_deref(),
        profile.hireable,
        profile.blog.as_deref(),
        profile.location.as_deref(),
        profile.followers as u32,
        profile.following as u32,
        profile.public_repos as u32,
        profile.created_at,
        profile.updated_at,
        now,
    )
    .await?;

    db.upsert_contribution(
        &github_id,
        source_repo_id,
        "contributor",
        contributions,
        now,
    )
    .await?;

    db.enqueue_task(
        "fetch_user_repos",
        login,
        json!({ "login": login, "developer_id": github_id }),
    )
    .await?;

    info!(login, "fetched user");
    Ok(())
}

async fn handle_fetch_user_repos(
    octocrab: &Octocrab,
    db: &AppDb,
    login: &str,
    developer_id: &str,
) -> anyhow::Result<()> {
    let now = Utc::now();
    let mut page = octocrab
        .users(login)
        .repos()
        .per_page(100)
        .page(1u8)
        .send()
        .await
        .context("GET /users/{login}/repos")?;

    loop {
        for repo in &page.items {
            let lang = repo
                .language
                .as_ref()
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if !lang.eq_ignore_ascii_case("rust") {
                continue;
            }
            let value = serde_json::to_value(repo)?;
            let Some(repo_record) = super::repo::repository_from_value(&value, now)
            else {
                warn!(login, repo = ?repo.full_name, "user-repo missing required fields, skipping");
                continue;
            };
            let repo_id = repo_record.github_id.clone();
            db.upsert_repository(&repo_record).await?;
            db.upsert_contribution(developer_id, &repo_id, "owner", 0, now)
                .await?;
        }

        page = match octocrab
            .get_page::<octocrab::models::Repository>(&page.next)
            .await
        {
            Ok(Some(p)) => p,
            Ok(None) => break,
            Err(e) => {
                warn!(error = %e, login, "next page failed");
                break;
            }
        };
    }

    info!(login, "fetched user repos");
    Ok(())
}

// Parse-request arms that used to live in `repo::parse_request`. When
// reviving, fold these into the active matcher.
fn parse_dev_request(kind: &str, p: &serde_json::Value) -> Option<DevRequest> {
    match kind {
        "fetch_contributors" => Some(DevRequest::FetchContributors {
            full_name: p.get("full_name")?.as_str()?.to_string(),
            repo_id: p.get("repo_id")?.as_str()?.to_string(),
        }),
        "fetch_user" => Some(DevRequest::FetchUser {
            login: p.get("login")?.as_str()?.to_string(),
            source_repo_id: p.get("source_repo_id")?.as_str()?.to_string(),
            contributions: p.get("contributions")?.as_u64()? as u32,
        }),
        "fetch_user_repos" => Some(DevRequest::FetchUserRepos {
            login: p.get("login")?.as_str()?.to_string(),
            developer_id: p.get("developer_id")?.as_str()?.to_string(),
        }),
        _ => None,
    }
}
