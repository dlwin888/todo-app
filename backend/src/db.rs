use postgresql_embedded::{PostgreSQL, Settings};
use sqlx::postgres::PgPoolOptions;
use sqlx::PgPool;

pub struct Db {
    /// 持有 PostgreSQL 实例，drop 时会停止数据库进程
    pub pg: PostgreSQL,
    pub pool: PgPool,
}

pub async fn init() -> anyhow::Result<Db> {
    // 默认配置基础上改两处：持久化 + 换端口避免冲突
    let mut settings = Settings::default();
    settings.temporary = false;    // 数据保留到本地目录
    settings.port = 5433;          // 避开默认 5432
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        .unwrap_or_else(|| std::path::PathBuf::from("."));
    settings.data_dir = exe_dir.join("pgdata");
    // 显式固定密码，避免每次启动密码漂移
    settings.password = "postgres".to_string();

    let mut pg = PostgreSQL::new(settings);

    tracing::info!("initializing postgresql (first run downloads binary, may take a while)...");
    pg.setup().await?;
    pg.start().await?;

    let s = pg.settings();
    let db_name = "todo";

    if !pg.database_exists(db_name).await? {
        pg.create_database(db_name).await?;
        tracing::info!("database '{}' created", db_name);
    }

    tracing::info!(
        "pg credentials: user={} password={}",
        s.username, s.password
    );

    let url = format!(
        "postgres://{}:{}@{}:{}/{}",
        s.username, s.password, s.host, s.port, db_name
    );
    tracing::info!("connecting to postgresql at {}:{}", s.host, s.port);

    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect(&url)
        .await?;

    Ok(Db { pg, pool })
}