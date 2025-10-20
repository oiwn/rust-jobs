#[path = "../src/main.rs"]
mod app;

use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use http_body_util::BodyExt;
use mongodb::{Client, Collection};
use serde_json::json;
use std::error::Error;
use tokio::runtime::{Handle, Runtime};
use tower::util::ServiceExt;

struct TestCollectionGuard {
    collection: Collection<app::CapitalDoc>,
}

impl TestCollectionGuard {
    fn new(collection: Collection<app::CapitalDoc>) -> Self {
        Self { collection }
    }
}

impl Drop for TestCollectionGuard {
    fn drop(&mut self) {
        if let Ok(handle) = Handle::try_current() {
            let cleanup_collection = self.collection.clone();
            handle.spawn(async move {
                let _ = cleanup_collection.drop().await;
            });
        } else if let Ok(runtime) = Runtime::new() {
            let cleanup_collection = self.collection.clone();
            runtime.block_on(async move {
                let _ = cleanup_collection.drop().await;
            });
        }
    }
}

async fn setup_collection()
-> Result<(Collection<app::CapitalDoc>, TestCollectionGuard), Box<dyn Error>> {
    let mongo_uri = std::env::var("MONGODB_URI")
        .unwrap_or_else(|_| "mongodb://localhost:27017".to_string());
    let client = Client::with_uri_str(mongo_uri).await?;
    let database = client.database("countries_capitals");
    let collection = database.collection::<app::CapitalDoc>("rust_jobs_test");

    let _ = collection.drop().await;
    let guard = TestCollectionGuard::new(collection.clone());

    Ok((collection, guard))
}

#[tokio::test]
async fn ping_and_get_capital_flow() -> Result<(), Box<dyn Error>> {
    let (collection, _guard) = setup_collection().await?;

    collection
        .insert_many(vec![
            app::CapitalDoc::new("Greece", "Athens"),
            app::CapitalDoc::new("Japan", "Tokyo"),
        ])
        .await?;

    let state = app::AppState::new(collection.clone());
    let app = app::build_app(state);

    let ping_response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/ping")
                .method("GET")
                .body(Body::empty())?,
        )
        .await?;
    assert_eq!(ping_response.status(), StatusCode::OK);
    let ping_body = ping_response.into_body().collect().await?.to_bytes();
    let ping_json: serde_json::Value = serde_json::from_slice(&ping_body)?;
    assert_eq!(ping_json, json!({ "response": "pong" }));

    let capital_response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/capitals/greece")
                .method("GET")
                .body(Body::empty())?,
        )
        .await?;
    assert_eq!(capital_response.status(), StatusCode::OK);
    let capital_body = capital_response.into_body().collect().await?.to_bytes();
    let capital_json: serde_json::Value = serde_json::from_slice(&capital_body)?;
    assert_eq!(
        capital_json,
        json!({ "_id": "Greece", "capital": "Athens" })
    );

    let upper_request = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/capitals/JAPAN")
                .method("GET")
                .body(Body::empty())?,
        )
        .await?;
    assert_eq!(upper_request.status(), StatusCode::OK);
    let upper_body = upper_request.into_body().collect().await?.to_bytes();
    let upper_json: serde_json::Value = serde_json::from_slice(&upper_body)?;
    assert_eq!(upper_json, json!({ "_id": "Japan", "capital": "Tokyo" }));

    let missing_response = app
        .oneshot(
            Request::builder()
                .uri("/capitals/unknown")
                .method("GET")
                .body(Body::empty())?,
        )
        .await?;
    assert_eq!(missing_response.status(), StatusCode::NOT_FOUND);
    let missing_body = missing_response.into_body().collect().await?.to_bytes();
    let missing_json: serde_json::Value = serde_json::from_slice(&missing_body)?;
    assert_eq!(missing_json, json!({ "error": "Country not found" }));

    Ok(())
}
