use axum::extract::{Multipart, Path, State};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use sqlx::PgPool;
use std::collections::HashSet;
use std::path::PathBuf;
use tokio::io::AsyncWriteExt;

use crate::auth::CurrentUser;
use crate::error::{AppError, Result};
use crate::models::Attachment;

fn attachments_dir() -> PathBuf {
    let home = std::env::var("USERPROFILE").unwrap_or_else(|_| ".".to_string());
    PathBuf::from(home)
        .join(".theseus")
        .join("pgdata")
        .join("attachments")
}

async fn ensure_owner(pool: &PgPool, note_id: i64, user_id: i64) -> Result<()> {
    let exists: Option<(i64,)> =
        sqlx::query_as("SELECT id FROM notes WHERE id = $1 AND user_id = $2")
            .bind(note_id)
            .bind(user_id)
            .fetch_optional(pool)
            .await?;
    if exists.is_none() {
        return Err(AppError::new(StatusCode::NOT_FOUND, "note not found"));
    }
    Ok(())
}

pub async fn upload(
    State(pool): State<PgPool>,
    Extension(user): Extension<CurrentUser>,
    Path(note_id): Path<i64>,
    mut multipart: Multipart,
) -> Result<Json<Attachment>> {
    ensure_owner(&pool, note_id, user.id).await?;

    let mut filename = None;
    let mut content_type = None;
    let mut bytes = Vec::new();

    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| AppError::bad_request(format!("multipart error: {e}")))?
    {
        if field.name() == Some("file") {
            filename = field.file_name().map(|s| s.to_string());
            content_type = field.content_type().map(|s| s.to_string());
            bytes = field
                .bytes()
                .await
                .map_err(|e| AppError::bad_request(format!("read error: {e}")))?
                .to_vec();
            break;
        }
    }

    let filename = filename.unwrap_or_else(|| "file".to_string());
    let content_type = content_type.unwrap_or_else(|| "application/octet-stream".to_string());
    if bytes.is_empty() {
        return Err(AppError::bad_request("file is empty"));
    }

    let dir = attachments_dir().join(note_id.to_string());
    tokio::fs::create_dir_all(&dir)
        .await
        .map_err(|e| AppError::internal(format!("mkdir: {e}")))?;

    let storage_id = uuid::Uuid::new_v4().to_string();
    let storage_path = dir.join(&storage_id);

    let mut f = tokio::fs::File::create(&storage_path)
        .await
        .map_err(|e| AppError::internal(format!("create file: {e}")))?;
    f.write_all(&bytes)
        .await
        .map_err(|e| AppError::internal(format!("write: {e}")))?;
    f.flush()
        .await
        .map_err(|e| AppError::internal(format!("flush: {e}")))?;

    let att = sqlx::query_as::<_, Attachment>(
        "INSERT INTO attachments (note_id, filename, content_type, size_bytes, storage_path) \
         VALUES ($1, $2, $3, $4, $5) \
         RETURNING id, note_id, filename, content_type, size_bytes, created_at",
    )
    .bind(note_id)
    .bind(&filename)
    .bind(&content_type)
    .bind(bytes.len() as i64)
    .bind(storage_path.to_string_lossy().to_string())
    .fetch_one(&pool)
    .await?;

    Ok(Json(att))
}

pub async fn list(
    State(pool): State<PgPool>,
    Extension(user): Extension<CurrentUser>,
    Path(note_id): Path<i64>,
) -> Result<Json<Vec<Attachment>>> {
    ensure_owner(&pool, note_id, user.id).await?;
    let rows = sqlx::query_as::<_, Attachment>(
        "SELECT id, note_id, filename, content_type, size_bytes, created_at \
         FROM attachments WHERE note_id = $1 ORDER BY id DESC",
    )
    .bind(note_id)
    .fetch_all(&pool)
    .await?;
    Ok(Json(rows))
}

pub async fn download(
    State(pool): State<PgPool>,
    Extension(user): Extension<CurrentUser>,
    Path((note_id, att_id)): Path<(i64, i64)>,
) -> Result<Response> {
    ensure_owner(&pool, note_id, user.id).await?;

    let row: Option<(String, String, String)> = sqlx::query_as(
        "SELECT content_type, storage_path, filename \
         FROM attachments WHERE id = $1 AND note_id = $2",
    )
    .bind(att_id)
    .bind(note_id)
    .fetch_optional(&pool)
    .await?;

    let (content_type, path, filename) =
        row.ok_or_else(|| AppError::new(StatusCode::NOT_FOUND, "attachment not found"))?;

    let bytes = tokio::fs::read(&path)
        .await
        .map_err(|e| AppError::internal(format!("read file: {e}")))?;

    let disposition = format!("inline; filename=\"{}\"", filename.replace('"', "_"));

    Ok((
        [
            (header::CONTENT_TYPE, content_type),
            (header::CONTENT_DISPOSITION, disposition),
        ],
        bytes,
    )
        .into_response())
}

pub async fn delete(
    State(pool): State<PgPool>,
    Extension(user): Extension<CurrentUser>,
    Path((note_id, att_id)): Path<(i64, i64)>,
) -> Result<Json<serde_json::Value>> {
    ensure_owner(&pool, note_id, user.id).await?;

    let row: Option<(String,)> = sqlx::query_as(
        "DELETE FROM attachments WHERE id = $1 AND note_id = $2 RETURNING storage_path",
    )
    .bind(att_id)
    .bind(note_id)
    .fetch_optional(&pool)
    .await?;

    let (path,) =
        row.ok_or_else(|| AppError::new(StatusCode::NOT_FOUND, "attachment not found"))?;

    if let Err(e) = tokio::fs::remove_file(&path).await {
        tracing::warn!("failed to remove file {path}: {e}");
    }

    Ok(Json(serde_json::json!({ "deleted": att_id })))
}

/// 定时清理：扫描磁盘上的孤儿附件文件（无对应 DB 记录）
pub async fn run_cleanup(pool: &PgPool) -> anyhow::Result<()> {
    let dir = attachments_dir();
    if !dir.exists() {
        return Ok(());
    }

    let known: Vec<(String,)> = sqlx::query_as("SELECT storage_path FROM attachments")
        .fetch_all(pool)
        .await?;
    let known: HashSet<String> = known.into_iter().map(|(s,)| s).collect();

    let mut stack = vec![dir];
    let mut orphans: Vec<PathBuf> = Vec::new();

    while let Some(d) = stack.pop() {
        let mut rd = match tokio::fs::read_dir(&d).await {
            Ok(r) => r,
            Err(_) => continue,
        };
        while let Ok(Some(entry)) = rd.next_entry().await {
            let p = entry.path();
            let ft = entry.file_type().await?;
            if ft.is_dir() {
                stack.push(p);
            } else if let Some(s) = p.to_str() {
                if !known.contains(s) {
                    orphans.push(p);
                }
            }
        }
    }

    if orphans.is_empty() {
        return Ok(());
    }

    tracing::info!("cleaning {} orphan attachment files", orphans.len());
    for p in orphans {
        if let Err(e) = tokio::fs::remove_file(&p).await {
            tracing::warn!("remove {p:?}: {e}");
        }
    }
    Ok(())
}