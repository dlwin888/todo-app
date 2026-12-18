mod auth;
mod db;
mod error;
mod models;
mod notes;

use axum::http::{header, StatusCode, Uri};
use axum::middleware;
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, patch, post};
use axum::Router;
use rust_embed::RustEmbed;
use tower_http::trace::TraceLayer;

#[derive(RustEmbed)]
#[folder = "$CARGO_MANIFEST_DIR/../frontend/dist"]
struct Assets;

async fn static_handler(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    let path = if path.is_empty() { "index.html" } else { path };

    if let Some(content) = Assets::get(path) {
        let mime = mime_guess::from_path(path).first_or_octet_stream();
        return (
            [(header::CONTENT_TYPE, mime.as_ref())],
            content.data,
        )
            .into_response();
    }

    // SPA fallback：非 API 的未知路径都回 index.html
    match Assets::get("index.html") {
        Some(index) => Html(index.data).into_response(),
        None => (StatusCode::NOT_FOUND, "index.html missing").into_response(),
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt::init();

    let db = db::init().await?;
    sqlx::migrate!("./migrations").run(&db.pool).await?;
    tracing::info!("migrations applied");

    let auth_routes = Router::new()
        .route("/register", post(auth::register))
        .route("/login", post(auth::login));

    let protected_routes = Router::new()
        .route("/me", get(auth::me))
        .route("/notes", get(notes::list_notes).post(notes::create_note))
        .route(
            "/notes/{id}",
            patch(notes::update_note).delete(notes::delete_note),
        )
        .route_layer(middleware::from_fn(auth::require_auth));

    let app = Router::new()
        .nest("/api/auth", auth_routes)
        .nest("/api", protected_routes)
        .fallback(static_handler)
        .layer(TraceLayer::new_for_http())
        .with_state(db.pool.clone());

    let listener = tokio::net::TcpListener::bind("0.0.0.0:3000").await?;
    tracing::info!("listening on http://0.0.0.0:3000");

    axum::serve(listener, app).await?;
    drop(db);
    Ok(())
}