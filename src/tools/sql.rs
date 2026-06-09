use crate::db::AppDb;

pub async fn run(db: &AppDb, sql: &str) -> anyhow::Result<()> {
    let rows = db.run_query(sql).await?;
    println!("{}", serde_json::to_string_pretty(&rows)?);
    Ok(())
}
