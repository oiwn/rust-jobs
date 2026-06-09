mod crawl;
mod db;
mod models;
mod scanner;
mod tools;

use clap::{Parser, Subcommand, ValueEnum};

#[derive(Parser)]
#[command(
    name = "rust-jobs",
    about = "Catalog of Rust developers with proven records"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Collect Rust repositories by iterating the hardcoded topic dictionary
    Repos {
        /// Restrict to a single topic (debugging). Default: iterate all topics.
        #[arg(long)]
        topic: Option<String>,

        /// Per-topic cap on repos to enqueue. Omit to take everything search returns (GitHub caps at 1000 per query).
        #[arg(long)]
        max_repos: Option<u32>,
    },

    /// Sample GitHub API data to inform data model design
    Sample {
        /// Search query
        #[arg(short, long)]
        query: String,

        /// Maximum repositories to sample
        #[arg(long, default_value = "5")]
        max_repos: u32,

        /// Contributors per repo
        #[arg(long, default_value = "3")]
        contributors: u32,
    },

    /// Show database statistics
    Stats,

    /// List entities from the database
    List {
        #[command(subcommand)]
        entity: ListEntity,
    },

    /// Diagnostic tools (LLM-callable). See `rustjobs tool --help`.
    Tool {
        #[command(subcommand)]
        tool: ToolCmd,
    },
}

#[derive(Subcommand)]
enum ToolCmd {
    /// Summarize the crawl_task queue: status counts, kind counts, last 5 failures
    Queue,
    /// Run an arbitrary SurrealQL statement, return rows as pretty JSON
    Sql {
        /// SurrealQL statement, e.g. "SELECT count() FROM repository GROUP ALL"
        sql: String,
    },
}

#[derive(Subcommand)]
enum ListEntity {
    /// List top developers
    Developers {
        /// Maximum results
        #[arg(long, default_value = "10")]
        limit: u32,

        /// Sort by field
        #[arg(long, default_value = "followers")]
        sort: DevSort,
    },
    /// List top repositories
    Repos {
        /// Maximum results
        #[arg(long, default_value = "10")]
        limit: u32,

        /// Sort by field
        #[arg(long, default_value = "stars")]
        sort: RepoSort,
    },
}

#[derive(ValueEnum, Clone)]
enum DevSort {
    Followers,
    Repos,
}

#[derive(ValueEnum, Clone)]
enum RepoSort {
    Stars,
    Forks,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    rustls::crypto::ring::default_provider()
        .install_default()
        .expect("failed to install rustls ring crypto provider");

    tracing_subscriber::fmt()
        .with_env_filter(
            std::env::var("RUST_LOG").unwrap_or_else(|_| "info".to_string()),
        )
        .init();

    let cli = Cli::parse();

    match cli.command {
        Command::Repos { topic, max_repos } => {
            let token = require_token()?;
            let db = init_db().await?;
            db.load_schema().await?;
            crawl::run_repos(&token, db, topic.as_deref(), max_repos).await?;
        }
        Command::Sample {
            query,
            max_repos,
            contributors,
        } => {
            let token = require_token()?;
            scanner::run_sample(&token, &query, max_repos, contributors).await?;
        }
        Command::Tool { tool } => {
            let db = init_db().await?;
            db.load_schema().await?;
            match tool {
                ToolCmd::Queue => tools::queue::inspect(&db).await?,
                ToolCmd::Sql { sql } => tools::sql::run(&db, &sql).await?,
            }
        }
        Command::Stats => {
            let db = init_db().await?;
            db.load_schema().await?;
            let devs = db.count_developers().await?;
            let repos = db.count_repositories().await?;
            let contribs = db.count_contributions().await?;
            println!("developers:   {devs}");
            println!("repositories: {repos}");
            println!("contributions:{contribs}");
        }
        Command::List { entity } => {
            let db = init_db().await?;
            db.load_schema().await?;
            match entity {
                ListEntity::Developers { limit, sort } => {
                    let devs =
                        db.list_developers(limit, dev_sort_str(&sort)).await?;
                    for d in devs {
                        println!(
                            "{:<12} {:<30} followers={:<6} repos={:<4} {}",
                            d.github_id,
                            d.login,
                            d.followers,
                            d.public_repos,
                            d.name.as_deref().unwrap_or(""),
                        );
                    }
                }
                ListEntity::Repos { limit, sort } => {
                    let repos =
                        db.list_repositories(limit, repo_sort_str(&sort)).await?;
                    for r in repos {
                        println!(
                            "{:<12} {:<40} stars={:<6} forks={:<4} {}",
                            r.github_id,
                            r.full_name,
                            r.stargazers_count,
                            r.forks_count,
                            r.language.as_deref().unwrap_or(""),
                        );
                    }
                }
            }
        }
    }

    Ok(())
}

async fn init_db() -> anyhow::Result<std::sync::Arc<db::AppDb>> {
    db::AppDb::new("./data", "rust_jobs", "catalog").await
}

fn dev_sort_str(s: &DevSort) -> &str {
    match s {
        DevSort::Followers => "followers",
        DevSort::Repos => "repos",
    }
}

fn repo_sort_str(s: &RepoSort) -> &str {
    match s {
        RepoSort::Stars => "stars",
        RepoSort::Forks => "forks",
    }
}

fn require_token() -> anyhow::Result<String> {
    std::env::var("GITHUB_TOKEN").map_err(|_| {
        anyhow::anyhow!("GITHUB_TOKEN environment variable is required")
    })
}
