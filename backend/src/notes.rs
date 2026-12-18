use axum::extract::{Path, State};
use axum::{Extension, Json};
use sqlx::PgPool;

use crate::auth::CurrentUser;
use crate::error::{AppError, Result};
use crate::models::{CreateNote, Note, UpdateNote};

pub async fn list_notes(
    State(pool): State<PgPool>,
    Extension(user): Extension<CurrentUser>,
) -> Result<Json<Vec<Note>>> {
    let notes = sqlx::query_as::<_, Note>(
        "SELECT id, title, content, created_at, updated_at \
         FROM notes WHERE user_id = $1 ORDER BY updated_at DESC",
    )
    .bind(user.id)
    .fetch_all(&pool)
    .await?;
    Ok(Json(notes))
}

pub async fn create_note(
    State(pool): State<PgPool>,
    Extension(user): Extension<CurrentUser>,
    Json(req): Json<CreateNote>,
) -> Result<Json<Note>> {
    let title = req.title.trim();
    if title.is_empty() {
        return Err(AppError::bad_request("title required"));
    }

    let note = sqlx::query_as::<_, Note>(
        "INSERT INTO notes (user_id, title, content) VALUES ($1, $2, $3) \
         RETURNING id, title, content, created_at, updated_at",
    )
    .bind(user.id)
    .bind(title)
    .bind(&req.content)
    .fetch_one(&pool)
    .await?;
    Ok(Json(note))
}

pub async fn update_note(
    State(pool): State<PgPool>,
    Extension(user): Extension<CurrentUser>,
    Path(id): Path<i64>,
    Json(req): Json<UpdateNote>,
) -> Result<Json<Note>> {
    let note = sqlx::query_as::<_, Note>(
        r#"
        UPDATE notes
        SET title = COALESCE($1, title),
            content = COALESCE($2, content),
            updated_at = NOW()
        WHERE id = $3 AND user_id = $4
        RETURNING id, title, content, created_at, updated_at
        "#,
    )
    .bind(req.title)
    .bind(req.content)
    .bind(id)
    .bind(user.id)
    .fetch_optional(&pool)
    .await?
    .ok_or_else(|| AppError::new(axum::http::StatusCode::NOT_FOUND, "note not found"))?;
    Ok(Json(note))
}

pub async fn delete_note(
    State(pool): State<PgPool>,
    Extension(user): Extension<CurrentUser>,
    Path(id): Path<i64>,
) -> Result<Json<serde_json::Value>> {
    let res = sqlx::query("DELETE FROM notes WHERE id = $1 AND user_id = $2")
        .bind(id)
        .bind(user.id)
        .execute(&pool)
        .await?;
    if res.rows_affected() == 0 {
        return Err(AppError::new(
            axum::http::StatusCode::NOT_FOUND,
            "note not found",
        ));
    }
    Ok(Json(serde_json::json!({ "deleted": id })))
}