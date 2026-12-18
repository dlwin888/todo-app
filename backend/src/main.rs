mod db;
mod error;
mod handlers;
mod models;

use axum::routing::{get, patch};
use axum::Router;
use tower_http::services::{ServeDir, ServeFile};
use tower_http::trace::TraceLayer;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt::init();

    // 初始化嵌入式 PostgreSQL 并拿到连接池
    let db = db::init().await?;

    // 跑 migrations
    sqlx::migrate!("./migrations").run(&db.pool).await?;
    tracing::info!("migrations applied");

    // 静态文件（生产环境用；开发时前端走 vite）
    let static_service = ServeDir::new("../frontend/dist")
        .not_found_service(ServeFile::new("../frontend/dist/index.html"));

    let app = Router::new()
        .route(
            "/api/todos",
            get(handlers::list_todos).post(handlers::create_todo),
        )
        .route(
            "/api/todos/{id}",
            patch(handlers::update_todo).delete(handlers::delete_todo),
        )
        .fallback_service(static_service)
        .layer(TraceLayer::new_for_http())
        .with_state(db.pool.clone());

    let listener = tokio::net::TcpListener::bind("0.0.0.0:3000").await?;
    tracing::info!("listening on http://0.0.0.0:3000");

    axum::serve(listener, app).await?;

    // db 在这里 drop，PostgreSQL 停止 —— 这是预期行为
    drop(db);
    Ok(())
}