use serde::Serialize;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum IntendError {
    #[error("database error")]
    Db(#[from] rusqlite::Error),
    #[error("io error")]
    Io(#[from] std::io::Error),
    #[error("json error")]
    Json(#[from] serde_json::Error),
    #[error("{0}")]
    Message(String),
    #[error("This database was written by a newer Intend.")]
    NewerDatabase,
    #[error("The database could not be opened.")]
    CorruptDatabase,
}

impl Serialize for IntendError {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

pub type Result<T> = std::result::Result<T, IntendError>;
