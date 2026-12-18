use argon2::password_hash::{rand_core::OsRng, SaltString};
use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier};
use axum::extract::{Request, State};
use axum::http::header::AUTHORIZATION;
use axum::middleware::Next;
use axum::response::Response;
use axum::{Extension, Json};
use jsonwebtoken::{decode, encode, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;

use crate::error::{AppError, Result};
use crate::models::{AuthResponse, LoginRequest, RegisterRequest};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Claims {
    pub sub: i64,
    pub username: String,
    pub exp: usize,
}

#[derive(Debug, Clone)]
pub struct CurrentUser {
    pub id: i64,
    pub username: String,
}

fn secret() -> String {
    std::env::var("JWT_SECRET").unwrap_or_else(|_| "dev-secret-change-me".to_string())
}

fn hash_password(password: &str) -> Result<String> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| AppError::internal(e.to_string()))
}

fn verify_password(password: &str, hash: &str) -> bool {
    PasswordHash::new(hash)
        .map(|p| {
            Argon2::default()
                .verify_password(password.as_bytes(), &p)
                .is_ok()
        })
        .unwrap_or(false)
}

fn issue_token(user_id: i64, username: &str) -> Result<String> {
    let exp = (chrono::Utc::now() + chrono::Duration::hours(24)).timestamp() as usize;
    let claims = Claims {
        sub: user_id,
        username: username.to_string(),
        exp,
    };

    // jsonwebtoken 12.0: from_secret 返回 Result
    let encoding_key = EncodingKey::from_secret(secret().as_bytes())
        .map_err(|e| AppError::internal(e.to_string()))?;

    encode(&Header::default(), &claims, &encoding_key)
        .map_err(|e| AppError::internal(e.to_string()))
}

pub async fn register(
    State(pool): State<PgPool>,
    Json(req): Json<RegisterRequest>,
) -> Result<Json<AuthResponse>> {
    let username = req.username.trim();
    if username.is_empty() {
        return Err(AppError::bad_request("username required"));
    }
    if req.password.len() < 6 {
        return Err(AppError::bad_request(
            "password must be at least 6 characters",
        ));
    }

    let hash = hash_password(&req.password)?;

    let row: Option<(i64,)> = sqlx::query_as(
        "INSERT INTO users (username, password_hash) VALUES ($1, $2) \
         ON CONFLICT (username) DO NOTHING RETURNING id",
    )
    .bind(username)
    .bind(&hash)
    .fetch_optional(&pool)
    .await?;

    let (id,) = row.ok_or_else(|| AppError::conflict("username already exists"))?;
    let token = issue_token(id, username)?;

    Ok(Json(AuthResponse {
        token,
        user_id: id,
        username: username.to_string(),
    }))
}

pub async fn login(
    State(pool): State<PgPool>,
    Json(req): Json<LoginRequest>,
) -> Result<Json<AuthResponse>> {
    let row: Option<(i64, String)> =
        sqlx::query_as("SELECT id, password_hash FROM users WHERE username = $1")
            .bind(&req.username)
            .fetch_optional(&pool)
            .await?;

    let (id, hash) = row.ok_or_else(|| AppError::unauthorized("invalid credentials"))?;
    if !verify_password(&req.password, &hash) {
        return Err(AppError::unauthorized("invalid credentials"));
    }

    let token = issue_token(id, &req.username)?;
    Ok(Json(AuthResponse {
        token,
        user_id: id,
        username: req.username,
    }))
}

pub async fn me(Extension(user): Extension<CurrentUser>) -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "id": user.id,
        "username": user.username
    }))
}

/// 认证中间件：校验 Bearer token，把 CurrentUser 注入请求扩展
pub async fn require_auth(mut req: Request, next: Next) -> Result<Response> {
    let token = req
        .headers()
        .get(AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .ok_or_else(|| AppError::unauthorized("missing bearer token"))?
        .to_string();

    // jsonwebtoken 12.0: from_secret 返回 Result
    let decoding_key = DecodingKey::from_secret(secret().as_bytes())
        .map_err(|e| AppError::internal(e.to_string()))?;

    let data = decode::<Claims>(&token, &decoding_key, &Validation::default())
        .map_err(|_| AppError::unauthorized("invalid token"))?;

    req.extensions_mut().insert(CurrentUser {
        id: data.claims.sub,
        username: data.claims.username,
    });

    Ok(next.run(req).await)
}