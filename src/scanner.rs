use std::fs;
use std::path::PathBuf;

use serde_json::Value;
use tracing::info;

const SAMPLE_DIR: &str = "samples";

#[allow(dead_code)]
pub async fn run_scan(
    token: &str,
    query: &str,
    max_repos: u32,
) -> anyhow::Result<()> {
    let octocrab = build_client(token)?;

    let mut repos_collected = 0u32;
    let mut current_page = 1u8;

    info!(query, max_repos, "starting scan");

    while repos_collected < max_repos {
        let page = octocrab
            .search()
            .repositories(&build_rust_query(query))
            .page(current_page)
            .per_page(30)
            .send()
            .await?;

        let items = page.items;
        if items.is_empty() {
            break;
        }

        for repo in &items {
            if repos_collected >= max_repos {
                break;
            }

            info!(
                repo = repo.full_name.as_deref().unwrap_or("unknown"),
                stars = repo.stargazers_count.unwrap_or(0),
                "found repo"
            );

            repos_collected += 1;
        }

        current_page += 1;
    }

    info!(repos_collected, "scan complete");
    Ok(())
}

pub async fn run_sample(
    token: &str,
    query: &str,
    max_repos: u32,
    contributors_per_repo: u32,
) -> anyhow::Result<()> {
    let octocrab = build_client(token)?;

    info!(query, max_repos, contributors_per_repo, "starting sample");

    fs::create_dir_all(SAMPLE_DIR)?;

    let repos = search_repos(&octocrab, query, max_repos).await?;

    for (i, repo_name) in repos.iter().enumerate() {
        let (owner, repo) = split_full_name(repo_name)?;
        let dir = sample_repo_dir(repo_name)?;
        fs::create_dir_all(&dir)?;

        info!(i, owner, repo, "sampling repo");

        // Repo details
        let repo_json: Value = octocrab
            .get(&format!("/repos/{}/{}", owner, repo), None::<&()>)
            .await?;
        write_json(&dir.join("repo.json"), &repo_json)?;

        // Contributors
        let contributors_json: Value = octocrab
            .get(
                &format!("/repos/{}/{}/contributors", owner, repo),
                Some(&[("per_page", contributors_per_repo.to_string())]),
            )
            .await?;
        write_json(&dir.join("contributors.json"), &contributors_json)?;

        // User profiles
        if let Some(contributors) = contributors_json.as_array() {
            for (j, contributor) in contributors.iter().enumerate() {
                if j as u32 >= contributors_per_repo {
                    break;
                }
                let login = contributor["login"].as_str().unwrap_or_default();
                if login.is_empty() {
                    continue;
                }
                let user_json: Value = octocrab
                    .get(&format!("/users/{}", login), None::<&()>)
                    .await?;
                write_json(&dir.join(format!("user_{}.json", j)), &user_json)?;
                info!(login, "sampled user");
            }
        }

        info!(repo_name, "done");
    }

    info!("sample complete");
    Ok(())
}

fn split_full_name(full_name: &str) -> anyhow::Result<(&str, &str)> {
    let (owner, repo) = full_name
        .split_once('/')
        .ok_or_else(|| anyhow::anyhow!("invalid full_name: {}", full_name))?;
    Ok((owner, repo))
}

fn sample_repo_dir(full_name: &str) -> anyhow::Result<PathBuf> {
    let sanitized = full_name.replace('/', "_");
    Ok(PathBuf::from(SAMPLE_DIR).join(sanitized))
}

fn write_json(path: &PathBuf, value: &Value) -> anyhow::Result<()> {
    let file = fs::File::create(path)?;
    serde_json::to_writer_pretty(file, value)?;
    Ok(())
}

async fn search_repos(
    octocrab: &octocrab::Octocrab,
    query: &str,
    max_repos: u32,
) -> anyhow::Result<Vec<String>> {
    let mut repos = Vec::new();
    let mut current_page = 1u8;

    while repos.len() < max_repos as usize {
        let page: Value = octocrab
            .get(
                "/search/repositories",
                Some(&[
                    ("q", build_rust_query(query)),
                    ("page", current_page.to_string()),
                    ("per_page", "30".to_string()),
                ]),
            )
            .await?;

        let items = match page["items"].as_array() {
            Some(items) => items,
            None => break,
        };

        if items.is_empty() {
            break;
        }

        for item in items {
            if repos.len() >= max_repos as usize {
                break;
            }
            if let Some(full_name) = item["full_name"].as_str() {
                info!(
                    repo = full_name,
                    stars = item["stargazers_count"].as_u64().unwrap_or(0),
                    language = item["language"].as_str().unwrap_or(""),
                    "found repo"
                );
                repos.push(full_name.to_string());
            }
        }

        current_page += 1;
    }

    Ok(repos)
}

fn build_client(token: &str) -> anyhow::Result<octocrab::Octocrab> {
    Ok(octocrab::OctocrabBuilder::new()
        .personal_token(token.to_string())
        .build()?)
}

fn build_rust_query(user_query: &str) -> String {
    format!("{} language:rust", user_query)
}
