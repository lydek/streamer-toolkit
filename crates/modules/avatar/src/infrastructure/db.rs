//! Interactions in SQLite (`avatar_interactions`). The steps and triggers are stored as JSON.

use sqlx::{SqlitePool, migrate::Migrator};

use crate::{
    application::{InteractionRepository, RepositoryError},
    domain::{Interaction, Trigger},
};

pub static MIGRATOR: Migrator = sqlx::migrate!();

pub struct SqliteInteractions {
    pool: SqlitePool,
}

impl SqliteInteractions {
    pub(crate) fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

fn storage(e: impl std::fmt::Display) -> RepositoryError {
    RepositoryError(e.to_string())
}

fn json(value: &impl serde::Serialize) -> Result<String, RepositoryError> {
    serde_json::to_string(value).map_err(storage)
}

impl InteractionRepository for SqliteInteractions {
    async fn list(&self) -> Result<Vec<Interaction>, RepositoryError> {
        let rows: Vec<(String, String, String, String)> =
            sqlx::query_as("SELECT id, name, steps, triggers FROM avatar_interactions ORDER BY id")
                .fetch_all(&self.pool)
                .await
                .map_err(storage)?;
        rows.into_iter()
            .map(|(id, name, steps, triggers)| {
                Ok(Interaction {
                    id,
                    name,
                    // A row this version cannot read is an error, never silently left out.
                    steps: serde_json::from_str(&steps).map_err(storage)?,
                    triggers: serde_json::from_str(&triggers).map_err(storage)?,
                })
            })
            .collect()
    }

    async fn insert(&self, i: &Interaction) -> Result<(), RepositoryError> {
        sqlx::query(
            "INSERT INTO avatar_interactions (id, name, steps, triggers) VALUES (?, ?, ?, ?)",
        )
        .bind(&i.id)
        .bind(&i.name)
        .bind(json(&i.steps)?)
        .bind(json(&i.triggers)?)
        .execute(&self.pool)
        .await
        .map_err(storage)?;
        Ok(())
    }

    async fn update(&self, i: &Interaction) -> Result<bool, RepositoryError> {
        let done = sqlx::query(
            "UPDATE avatar_interactions SET name = ?, steps = ?, triggers = ? WHERE id = ?",
        )
        .bind(&i.name)
        .bind(json(&i.steps)?)
        .bind(json(&i.triggers)?)
        .bind(&i.id)
        .execute(&self.pool)
        .await
        .map_err(storage)?;
        Ok(done.rows_affected() == 1)
    }

    async fn edit_triggers(
        &self,
        mut edit: impl FnMut(&mut Vec<Trigger>) -> bool + Send,
    ) -> Result<bool, RepositoryError> {
        // Immediate: an edit saved from the page waits, instead of landing between the read and the writes.
        let mut tx = self
            .pool
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(storage)?;
        let rows: Vec<(String, String)> =
            sqlx::query_as("SELECT id, triggers FROM avatar_interactions ORDER BY id")
                .fetch_all(&mut *tx)
                .await
                .map_err(storage)?;
        let mut changed = false;
        for (id, triggers) in rows {
            let mut triggers: Vec<Trigger> = serde_json::from_str(&triggers).map_err(storage)?;
            if edit(&mut triggers) {
                sqlx::query("UPDATE avatar_interactions SET triggers = ? WHERE id = ?")
                    .bind(json(&triggers)?)
                    .bind(&id)
                    .execute(&mut *tx)
                    .await
                    .map_err(storage)?;
                changed = true;
            }
        }
        tx.commit().await.map_err(storage)?;
        Ok(changed)
    }

    async fn delete(&self, id: &str) -> Result<bool, RepositoryError> {
        let done = sqlx::query("DELETE FROM avatar_interactions WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(storage)?;
        Ok(done.rows_affected() == 1)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use sqlx::sqlite::SqlitePoolOptions;

    pub(crate) async fn pool() -> SqlitePool {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        MIGRATOR.run(&pool).await.unwrap();
        pool
    }
}
