use axum::extract::{Path, State};
use axum::Json;
use sqlx::PgPool;

use crate::error::Result;
use crate::models::{CreateTodo, Todo, UpdateTodo};

pub async fn list_todos(State(pool): State<PgPool>) -> Result<Json<Vec<Todo>>> {
    let todos = sqlx::query_as::<_, Todo>(
        "SELECT id, title, done, created_at FROM todos ORDER BY id DESC",
    )
    .fetch_all(&pool)
    .await?;
    Ok(Json(todos))
}

pub async fn create_todo(
    State(pool): State<PgPool>,
    Json(payload): Json<CreateTodo>,
) -> Result<Json<Todo>> {
    let todo = sqlx::query_as::<_, Todo>(
        "INSERT INTO todos (title) VALUES ($1) RETURNING id, title, done, created_at",
    )
    .bind(&payload.title)
    .fetch_one(&pool)
    .await?;
    Ok(Json(todo))
}

pub async fn update_todo(
    State(pool): State<PgPool>,
    Path(id): Path<i64>,
    Json(payload): Json<UpdateTodo>,
) -> Result<Json<Todo>> {
    let todo = sqlx::query_as::<_, Todo>(
        r#"
        UPDATE todos
        SET title = COALESCE($1, title),
            done  = COALESCE($2, done)
        WHERE id = $3
        RETURNING id, title, done, created_at
        "#,
    )
    .bind(payload.title)
    .bind(payload.done)
    .bind(id)
    .fetch_one(&pool)
    .await?;
    Ok(Json(todo))
}

pub async fn delete_todo(
    State(pool): State<PgPool>,
    Path(id): Path<i64>,
) -> Result<Json<serde_json::Value>> {
    sqlx::query("DELETE FROM todos WHERE id = $1")
        .bind(id)
        .execute(&pool)
        .await?;
    Ok(Json(serde_json::json!({ "deleted": id })))
}