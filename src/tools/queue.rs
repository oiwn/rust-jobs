use crate::db::AppDb;

pub async fn inspect(db: &AppDb) -> anyhow::Result<()> {
    // 1. counts by status
    let rows = db
        .run_query("SELECT status, count() AS n FROM crawl_task GROUP BY status")
        .await?;
    println!("By status:");
    if rows.is_empty() {
        println!("  (empty)");
    }
    for row in &rows {
        let status = row.get("status").and_then(|v| v.as_str()).unwrap_or("?");
        let n = row.get("n").and_then(|v| v.as_i64()).unwrap_or(0);
        println!("  {status:<13} {n}");
    }

    // 2. counts by kind
    let rows = db
        .run_query("SELECT kind, count() AS n FROM crawl_task GROUP BY kind")
        .await?;
    println!("\nBy kind:");
    if rows.is_empty() {
        println!("  (empty)");
    }
    for row in &rows {
        let kind = row.get("kind").and_then(|v| v.as_str()).unwrap_or("?");
        let n = row.get("n").and_then(|v| v.as_i64()).unwrap_or(0);
        println!("  {kind:<22} {n}");
    }

    // 3. last 5 failures
    let rows = db
        .run_query(
            "SELECT kind, dedupe_key, last_error, updated_at \
             FROM crawl_task \
             WHERE status = 'failed' \
             ORDER BY updated_at DESC \
             LIMIT 5",
        )
        .await?;
    println!("\nLast 5 failures:");
    if rows.is_empty() {
        println!("  (none)");
    }
    for row in &rows {
        let kind = row.get("kind").and_then(|v| v.as_str()).unwrap_or("?");
        let dedupe = row
            .get("dedupe_key")
            .and_then(|v| v.as_str())
            .unwrap_or("?");
        let err = row
            .get("last_error")
            .and_then(|v| v.as_str())
            .unwrap_or("?");
        let when = row
            .get("updated_at")
            .and_then(|v| v.as_str())
            .unwrap_or("?");
        println!("  {when}  {kind:<22} {dedupe}");
        println!("    └─ {err}");
    }

    Ok(())
}
