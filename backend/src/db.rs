use postgresql_embedded::{PostgreSQL, Settings};
use sqlx::postgres::PgPoolOptions;
use sqlx::PgPool;
use std::path::PathBuf;

pub struct Db {
    pub pg: PostgreSQL,
    pub pool: PgPool,
}

pub async fn init() -> anyhow::Result<Db> {
    let mut settings = Settings::default();
    settings.temporary = false;
    settings.port = 5433;
    settings.password = "postgres".to_string();
    settings.data_dir = PathBuf::from(
        std::env::var("PG_DATA_DIR").unwrap_or_else(|_| {
            let home = std::env::var("USERPROFILE").unwrap_or_else(|_| ".".to_string());
            format!("{home}/.theseus/pgdata/todo")
        }),
    );

    let mut pg = PostgreSQL::new(settings);

    tracing::info!("initializing postgresql...");
    pg.setup().await?;
    pg.start().await?;

    let s = pg.settings();
    let db_name = "todo";

    if !pg.database_exists(db_name).await? {
        pg.create_database(db_name).await?;
        tracing::info!("database '{}' created", db_name);
    }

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