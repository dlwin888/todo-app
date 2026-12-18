mod attachments;
mod auth;
mod db;
mod error;
mod markdown;
mod models;
mod notes;

use axum::extract::DefaultBodyLimit;
use axum::http::{header, StatusCode, Uri};
use axum::middleware;
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, patch, post};
use axum::Router;
use rust_embed::RustEmbed;
use std::time::Duration;
use tokio_util::sync::CancellationToken;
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

    // 清理任务
    let shutdown = CancellationToken::new();
    let cleanup_token = shutdown.clone();
    let cleanup_pool = db.pool.clone();
    let cleanup_task = tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(60));
        loop {
            tokio::select! {
                _ = cleanup_token.cancelled() => {
                    tracing::info!("cleanup task shutting down");
                    break;
                }
                _ = interval.tick() => {
                    if let Err(e) = attachments::run_cleanup(&cleanup_pool).await {
                        tracing::warn!("cleanup error: {e}");
                    }
                }
            }
        }
    });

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
        .route(
            "/notes/{note_id}/attachments",
            get(attachments::list).post(attachments::upload),
        )
        .route(
            "/notes/{note_id}/attachments/{att_id}",
            get(attachments::download).delete(attachments::delete),
        )
        .route_layer(middleware::from_fn(auth::require_auth));

    let app = Router::new()
        .nest("/api/auth", auth_routes)
        .nest("/api", protected_routes)
        .fallback(static_handler)
        .layer(DefaultBodyLimit::max(20 * 1024 * 1024))
        .layer(TraceLayer::new_for_http())
        .with_state(db.pool.clone());

    let listener = tokio::net::TcpListener::bind("0.0.0.0:3000").await?;
    tracing::info!("listening on http://0.0.0.0:3000");

    axum::serve(listener, app).await?;

    shutdown.cancel();
    let _ = cleanup_task.await;

    drop(db);
    Ok(())
}