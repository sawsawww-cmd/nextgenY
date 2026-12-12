use crate::domain::{AppError, Preset, Result, Settings, Stage, Task, now};
use rusqlite::{Connection, Error, ErrorCode, OptionalExtension, Transaction, params};
use serde::{Serialize, de::DeserializeOwned};
use std::path::Path;
use std::sync::{Mutex, MutexGuard};

const SCHEMA: &str = include_str!("../migrations/001.sql");

pub struct Store(Mutex<Connection>);

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        let open = || -> rusqlite::Result<Connection> {
            let mut db = Connection::open(path)?;
            db.busy_timeout(std::time::Duration::from_secs(3))?;
            let version: u32 = db.query_row("PRAGMA user_version", [], |row| row.get(0))?;
            if version == 0 {
                let transaction = db.transaction()?;
                transaction.execute_batch(SCHEMA)?;
                transaction.commit()?;
            }
            Ok(db)
        };
        match open() {
            Ok(db) => Ok(Self(Mutex::new(db))),
            Err(Error::SqliteFailure(error, _))
                if matches!(
                    error.code,
                    ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase
                ) =>
            {
                let suffix = now();
                for postfix in ["", "-wal", "-shm", "-journal"] {
                    let mut source = path.as_os_str().to_owned();
                    source.push(postfix);
                    let mut backup = path.as_os_str().to_owned();
                    backup.push(format!(".corrupt-{suffix}{postfix}"));
                    match std::fs::rename(source, backup) {
                        Ok(()) => {}
                        Err(error)
                            if !postfix.is_empty()
                                && error.kind() == std::io::ErrorKind::NotFound => {}
                        Err(_) => return Err(AppError::new("storage")),
                    }
                }
                Ok(Self(Mutex::new(open().map_err(storage_error)?)))
            }
            Err(error) => Err(storage_error(error)),
        }
    }

    fn db(&self) -> Result<MutexGuard<'_, Connection>> {
        self.0.lock().map_err(|_| AppError::new("storage"))
    }

    pub fn settings(&self) -> Result<Settings> {
        self.value("settings").map(Option::unwrap_or_default)
    }

    pub fn save_settings(&self, value: &Settings) -> Result<()> {
        self.set_value("settings", value)
    }

    pub fn presets(&self) -> Result<Vec<Preset>> {
        self.value("presets").map(Option::unwrap_or_default)
    }

    pub fn save_presets(&self, value: &[Preset]) -> Result<()> {
        self.set_value("presets", value)
    }

    pub fn value<T: DeserializeOwned>(&self, key: &str) -> Result<Option<T>> {
        let record: Option<String> = self
            .db()?
            .query_row(
                "SELECT payload FROM app_config WHERE key=?1",
                [key],
                |row| row.get(0),
            )
            .optional()
            .map_err(storage_error)?;
        record
            .map(|value| serde_json::from_str(&value).map_err(|_| AppError::new("storage")))
            .transpose()
    }

    pub fn set_value(&self, key: &str, value: &(impl Serialize + ?Sized)) -> Result<()> {
        let value = serde_json::to_string(value).map_err(|_| AppError::new("storage"))?;
        self.db()?.execute(
            "INSERT INTO app_config(key,payload) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET payload=excluded.payload",
            params![key, value],
        ).map_err(storage_error)?;
        Ok(())
    }

    pub fn load_tasks(&self) -> Result<Vec<Task>> {
        let db = self.db()?;
        let mut statement = db
            .prepare("SELECT payload FROM tasks ORDER BY queue_order, created")
            .map_err(storage_error)?;
        let rows = statement
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(storage_error)?;
        rows.map(|row| {
            serde_json::from_str(&row.map_err(storage_error)?).map_err(|_| AppError::new("storage"))
        })
        .collect()
    }

    pub fn save_tasks(&self, tasks: &[Task], record_history: bool) -> Result<()> {
        let mut db = self.db()?;
        let transaction = db.transaction().map_err(storage_error)?;
        for task in tasks {
            write_task(&transaction, task, record_history)?;
        }
        transaction.commit().map_err(storage_error)
    }

    pub fn remove_tasks(&self, ids: &[String]) -> Result<()> {
        let mut db = self.db()?;
        let transaction = db.transaction().map_err(storage_error)?;
        for id in ids {
            transaction
                .execute("DELETE FROM tasks WHERE id=?1", [id])
                .map_err(storage_error)?;
        }
        transaction.commit().map_err(storage_error)
    }
}

fn write_task(transaction: &Transaction<'_>, task: &Task, history: bool) -> Result<()> {
    let in_history = matches!(
        task.stage,
        Stage::Completed | Stage::Failed | Stage::Cancelled
    );
    if in_history && !history {
        transaction
            .execute("DELETE FROM tasks WHERE id=?1", [&task.id])
            .map_err(storage_error)?;
        return Ok(());
    }
    let payload = serde_json::to_string(task).map_err(|_| AppError::new("storage"))?;
    transaction.execute(
        "INSERT INTO tasks(id,created,queue_order,in_history,payload) VALUES(?1,?2,?3,?4,?5)
         ON CONFLICT(id) DO UPDATE SET queue_order=excluded.queue_order,in_history=excluded.in_history,payload=excluded.payload",
        params![task.id, i64::try_from(task.created).unwrap_or(i64::MAX), task.order, in_history, payload],
    ).map_err(storage_error)?;
    Ok(())
}

fn storage_error(error: Error) -> AppError {
    match error {
        Error::SqliteFailure(code, _) => {
            AppError::detail("storage", format!("SQLite {}", code.extended_code))
        }
        _ => AppError::new("storage"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_survive_restart() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("state.sqlite3");
        let storage = Store::open(&path).unwrap();
        assert_eq!(storage.settings().unwrap().downloads, 2);
        let settings = Settings {
            theme: "light".into(),
            history: false,
            ..Settings::default()
        };
        storage.save_settings(&settings).unwrap();
        drop(storage);
        let stored = Store::open(&path).unwrap().settings().unwrap();
        assert_eq!(stored.theme, "light");
        assert!(!stored.history);
    }

    #[test]
    fn preserves_corrupt_database() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("state.sqlite3");
        let invalid = b"This is a deliberately malformed database.";
        std::fs::write(&path, invalid).unwrap();
        let _ = Store::open(&path).unwrap();
        let backup = std::fs::read_dir(root.path())
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .find(|path| path.to_string_lossy().contains(".corrupt-"))
            .unwrap();
        assert_eq!(std::fs::read(backup).unwrap(), invalid);
    }
}
