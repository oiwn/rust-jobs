use axum::{
    Json, Router,
    extract::{Path, State},
    http::StatusCode,
    routing::get,
};
use mongodb::{Client, Collection, bson::doc};
use serde::{Deserialize, Serialize};
use std::net::SocketAddr;
use tokio::net::TcpListener;

#[derive(Clone)]
pub struct AppState {
    collection: Collection<CapitalDoc>,
}

impl AppState {
    pub fn new(collection: Collection<CapitalDoc>) -> Self {
        Self { collection }
    }
}

#[cfg_attr(test, allow(dead_code))]
#[tokio::main]
async fn main() {
    let mongo_uri = std::env::var("MONGODB_URI")
        .unwrap_or_else(|_| "mongodb://localhost:27017".to_string());
    let collection_name = std::env::var("CAPITALS_COLLECTION")
        .unwrap_or_else(|_| "capitals".to_string());

    let client = Client::with_uri_str(mongo_uri)
        .await
        .expect("failed to connect to MongoDB");
    let db = client.database("countries_capitals");
    let collection = db.collection::<CapitalDoc>(&collection_name);

    let state = AppState::new(collection);

    let app = build_app(state);

    let addr = SocketAddr::from(([0, 0, 0, 0], 3000));
    let listener = TcpListener::bind(&addr).await.unwrap();
    println!("listening on {}", addr);
    axum::serve(listener, app).await.unwrap();
}

pub fn build_app(state: AppState) -> Router {
    Router::new()
        .route("/ping", get(ping))
        .route("/capitals/{country}", get(get_capital))
        .with_state(state)
}

async fn ping() -> Json<PingResponse> {
    let response = PingResponse {
        response: "pong".to_string(),
    };
    Json(response)
}

#[derive(Serialize)]
struct PingResponse {
    response: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct CapitalDoc {
    #[serde(rename = "_id")]
    id: String,
    capital: String,
}

impl CapitalDoc {
    pub fn new(id: impl Into<String>, capital: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            capital: capital.into(),
        }
    }
}

#[derive(Debug, Serialize)]
struct ErrorResponse {
    error: String,
}

async fn get_capital(
    State(state): State<AppState>,
    Path(country): Path<String>,
) -> Result<Json<CapitalDoc>, (StatusCode, Json<ErrorResponse>)> {
    let normalized_country = normalize_country_name(&country);
    match state
        .collection
        .find_one(doc! {"_id": &normalized_country})
        .await
    {
        Ok(Some(doc)) => Ok(Json(doc)),
        Ok(None) => Err((
            StatusCode::NOT_FOUND,
            Json(ErrorResponse {
                error: "Country not found".to_string(),
            }),
        )),
        Err(err) => {
            eprintln!("database error: {}", err);
            Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ErrorResponse {
                    error: "Internal server error".to_string(),
                }),
            ))
        }
    }
}

fn normalize_country_name(country: &str) -> String {
    if country.is_empty() {
        return String::new();
    }

    let lower = country.to_lowercase();
    let mut chars = lower.chars();
    if let Some(first) = chars.next() {
        let mut normalized = first.to_uppercase().collect::<String>();
        normalized.push_str(chars.as_str());
        normalized
    } else {
        lower
    }
}

#[cfg(test)]
mod tests {
    use super::normalize_country_name;

    #[test]
    fn normalize_country_name_handles_varied_casing() {
        assert_eq!(normalize_country_name("greece"), "Greece");
        assert_eq!(normalize_country_name("GERMANY"), "Germany");
        assert_eq!(normalize_country_name("uNiTeD kIngDoM"), "United kingdom");
    }

    #[test]
    fn normalize_country_name_empty_input() {
        assert_eq!(normalize_country_name(""), "");
    }

    #[test]
    fn normalize_country_name_preserves_already_normalized() {
        assert_eq!(normalize_country_name("Canada"), "Canada");
    }

    #[test]
    fn normalize_country_name_single_character() {
        assert_eq!(normalize_country_name("a"), "A");
    }
}
