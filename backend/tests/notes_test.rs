use axum::http::StatusCode;
use axum::middleware;
use axum::routing::{get, patch, post};
use axum::Router;
use axum_test::TestServer;
use backend::{auth, notes};
use serde_json::json;
use sqlx::PgPool;

fn build_app(pool: PgPool) -> Router {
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

    Router::new()
        .nest("/api/auth", auth_routes)
        .nest("/api", protected_routes)
        .with_state(pool)
}

async fn register_user(server: &TestServer, username: &str, password: &str) -> String {
    let res = server
        .post("/api/auth/register")
        .json(&json!({ "username": username, "password": password }))
        .await;
    assert_eq!(res.status_code(), StatusCode::OK);
    let body: serde_json::Value = res.json();
    body["token"].as_str().unwrap().to_string()
}

#[sqlx::test]
async fn register_and_login(pool: PgPool) {
    let server = TestServer::new(build_app(pool));

    let res = server
        .post("/api/auth/register")
        .json(&json!({ "username": "alice", "password": "secret123" }))
        .await;
    assert_eq!(res.status_code(), StatusCode::OK);
    let body: serde_json::Value = res.json();
    assert_eq!(body["username"], "alice");
    assert!(body["token"].is_string());

    // 重复注册 → 409
    let res = server
        .post("/api/auth/register")
        .json(&json!({ "username": "alice", "password": "secret123" }))
        .await;
    assert_eq!(res.status_code(), StatusCode::CONFLICT);

    // 正确密码登录 → 200
    let res = server
        .post("/api/auth/login")
        .json(&json!({ "username": "alice", "password": "secret123" }))
        .await;
    assert_eq!(res.status_code(), StatusCode::OK);

    // 错误密码 → 401
    let res = server
        .post("/api/auth/login")
        .json(&json!({ "username": "alice", "password": "wrong" }))
        .await;
    assert_eq!(res.status_code(), StatusCode::UNAUTHORIZED);
}

#[sqlx::test]
async fn unauthenticated_notes_is_401(pool: PgPool) {
    let server = TestServer::new(build_app(pool));
    let res = server.get("/api/notes").await;
    assert_eq!(res.status_code(), StatusCode::UNAUTHORIZED);
}

#[sqlx::test]
async fn notes_crud(pool: PgPool) {
    let server = TestServer::new(build_app(pool));
    let token = register_user(&server, "alice", "secret123").await;

    // 创建
    let res = server
        .post("/api/notes")
        .authorization_bearer(&token)
        .json(&json!({ "title": "first", "content": "# hello" }))
        .await;
    assert_eq!(res.status_code(), StatusCode::OK);
    let created: serde_json::Value = res.json();
    let note_id = created["id"].as_i64().unwrap();
    let html = created["content_html"].as_str().unwrap();
    assert!(html.contains("<h1>"), "expected <h1> in: {html}");
    assert!(html.contains("hello"), "expected 'hello' in: {html}");

    // 列表
    let res = server
        .get("/api/notes")
        .authorization_bearer(&token)
        .await;
    assert_eq!(res.status_code(), StatusCode::OK);
    let list: Vec<serde_json::Value> = res.json();
    assert_eq!(list.len(), 1);

    // 更新
    let res = server
        .patch(&format!("/api/notes/{note_id}"))
        .authorization_bearer(&token)
        .json(&json!({ "content": "## updated" }))
        .await;
    assert_eq!(res.status_code(), StatusCode::OK);
    let updated: serde_json::Value = res.json();
    assert!(updated["content_html"].as_str().unwrap().contains("<h2>"));

    // 删除
    let res = server
        .delete(&format!("/api/notes/{note_id}"))
        .authorization_bearer(&token)
        .await;
    assert_eq!(res.status_code(), StatusCode::OK);

    // 删除后列表为空
    let res = server
        .get("/api/notes")
        .authorization_bearer(&token)
        .await;
    let list: Vec<serde_json::Value> = res.json();
    assert!(list.is_empty());
}

#[sqlx::test]
async fn notes_isolated_between_users(pool: PgPool) {
    let server = TestServer::new(build_app(pool));
    let alice_token = register_user(&server, "alice", "secret123").await;
    let bob_token = register_user(&server, "bob", "secret123").await;

    let res = server
        .post("/api/notes")
        .authorization_bearer(&alice_token)
        .json(&json!({ "title": "alice secret", "content": "" }))
        .await;
    let note_id = res.json::<serde_json::Value>()["id"].as_i64().unwrap();

    // bob 列表为空
    let res = server
        .get("/api/notes")
        .authorization_bearer(&bob_token)
        .await;
    let list: Vec<serde_json::Value> = res.json();
    assert!(list.is_empty());

    // bob 不能改 alice 的笔记
    let res = server
        .patch(&format!("/api/notes/{note_id}"))
        .authorization_bearer(&bob_token)
        .json(&json!({ "title": "hacked" }))
        .await;
    assert_eq!(res.status_code(), StatusCode::NOT_FOUND);

    // bob 不能删 alice 的笔记
    let res = server
        .delete(&format!("/api/notes/{note_id}"))
        .authorization_bearer(&bob_token)
        .await;
    assert_eq!(res.status_code(), StatusCode::NOT_FOUND);

    // alice 自己还能看到
    let res = server
        .get("/api/notes")
        .authorization_bearer(&alice_token)
        .await;
    let list: Vec<serde_json::Value> = res.json();
    assert_eq!(list.len(), 1);
}

#[sqlx::test]
async fn notes_search(pool: PgPool) {
    let server = TestServer::new(build_app(pool));
    let token = register_user(&server, "alice", "secret123").await;

    server
        .post("/api/notes")
        .authorization_bearer(&token)
        .json(&json!({ "title": "rust learning", "content": "axum framework" }))
        .await;
    server
        .post("/api/notes")
        .authorization_bearer(&token)
        .json(&json!({ "title": "vue tips", "content": "" }))
        .await;

    // 搜 "rust" 命中 title
    let res = server
        .get("/api/notes?q=rust")
        .authorization_bearer(&token)
        .await;
    let list: Vec<serde_json::Value> = res.json();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0]["title"], "rust learning");

    // 搜 "axum" 命中 content
    let res = server
        .get("/api/notes?q=axum")
        .authorization_bearer(&token)
        .await;
    let list: Vec<serde_json::Value> = res.json();
    assert_eq!(list.len(), 1);

    // 搜不存在的词
    let res = server
        .get("/api/notes?q=zzzzz")
        .authorization_bearer(&token)
        .await;
    let list: Vec<serde_json::Value> = res.json();
    assert!(list.is_empty());
}

#[sqlx::test]
async fn markdown_renders_tables(pool: PgPool) {
    let server = TestServer::new(build_app(pool));
    let token = register_user(&server, "alice", "secret123").await;

    let res = server
        .post("/api/notes")
        .authorization_bearer(&token)
        .json(&json!({
            "title": "md",
            "content": "| a | b |\n|---|---|\n| 1 | 2 |"
        }))
        .await;
    let created: serde_json::Value = res.json();
    let html = created["content_html"].as_str().unwrap();
    assert!(html.contains("<table>"), "expected <table> in: {html}");
    assert!(html.contains("<th>"), "expected <th> in: {html}");
}