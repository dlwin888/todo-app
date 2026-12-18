use axum::extract::{Path, Query, State};
use axum::{Extension, Json};
use serde::Deserialize;
use sqlx::PgPool;

use crate::auth::CurrentUser;
use crate::error::{AppError, Result};
use crate::markdown::render_markdown;
use crate::models::{CreateNote, Note, NoteOut, UpdateNote};

fn to_out(n: Note) -> NoteOut {
    let html = render_markdown(&n.content);
    NoteOut {
        id: n.id,
        title: n.title,
        content: n.content,
        content_html: html,
        created_at: n.created_at,
        updated_at: n.updated_at,
    }
}

#[derive(Deserialize, Default)]
pub struct NotesQuery {
    pub q: Option<String>,
}

pub async fn list_notes(
    State(pool): State<PgPool>,
    Extension(user): Extension<CurrentUser>,
    Query(q): Query<NotesQuery>,
) -> Result<Json<Vec<NoteOut>>> {
    let rows = if let Some(term) = q.q.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let pattern = format!("%{}%", term);
        sqlx::query_as::<_, Note>(
            "SELECT id, title, content, created_at, updated_at \
             FROM notes WHERE user_id = $1 \
             AND (title ILIKE $2 OR content ILIKE $2) \
             ORDER BY updated_at DESC",
        )
        .bind(user.id)
        .bind(pattern)
        .fetch_all(&pool)
        .await?
    } else {
        sqlx::query_as::<_, Note>(
            "SELECT id, title, content, created_at, updated_at \
             FROM notes WHERE user_id = $1 ORDER BY updated_at DESC",
        )
        .bind(user.id)
        .fetch_all(&pool)
        .await?
    };

    Ok(Json(rows.into_iter().map(to_out).collect()))
}

pub async fn create_note(
    State(pool): State<PgPool>,
    Extension(user): Extension<CurrentUser>,
    Json(req): Json<CreateNote>,
) -> Result<Json<NoteOut>> {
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
    Ok(Json(to_out(note)))
}

pub async fn update_note(
    State(pool): State<PgPool>,
    Extension(user): Extension<CurrentUser>,
    Path(id): Path<i64>,
    Json(req): Json<UpdateNote>,
) -> Result<Json<NoteOut>> {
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
    Ok(Json(to_out(note)))
}

pub async fn delete_note(
    State(pool): State<PgPool>,
    Extension(user): Extension<CurrentUser>,
    Path(id): Path<i64>,
) -> Result<Json<serde_json::Value>> {
    // 先收集该笔记的所有附件路径
    let paths: Vec<(String,)> = sqlx::query_as(
        "SELECT a.storage_path FROM attachments a \
         JOIN notes n ON a.note_id = n.id \
         WHERE n.id = $1 AND n.user_id = $2",
    )
    .bind(id)
    .bind(user.id)
    .fetch_all(&pool)
    .await?;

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

    // 删除磁盘文件（附件行已随 CASCADE 删除）
    for (path,) in paths {
        if let Err(e) = tokio::fs::remove_file(&path).await {
            tracing::warn!("failed to remove {path}: {e}");
        }
    }

    Ok(Json(serde_json::json!({ "deleted": id })))
}