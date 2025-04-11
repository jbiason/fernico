//! Holds a connection to the database

use std::{ops::Deref, path::Path};

use sqlx::{sqlite::SqliteConnectOptions, SqlitePool};

pub struct Connection(SqlitePool);

impl Connection {
    pub async fn new(path: &Path) -> Self {
        let options = SqliteConnectOptions::new()
            .filename(path.join("fernico.db"))
            .create_if_missing(true);

        let pool = SqlitePool::connect_with(options).await.unwrap();
        sqlx::migrate!("./migrations").run(&pool).await.unwrap();

        Self(pool)
    }
}

impl Deref for Connection {
    type Target = SqlitePool;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
