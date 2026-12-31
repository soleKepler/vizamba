//! Storage errors.

/// Everything that can go wrong in this crate. (The UI shows `to_string()`.)
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Another Vizamba already has the database open (redb allows one process at a time).
    #[error("another Vizamba is already running and using the database")]
    AlreadyOpen,
    #[error("database error: {0}")]
    Db(String),
    #[error("could not encode or decode a stored value: {0}")]
    Codec(#[from] postcard::Error),
    #[error("the database was written by a newer Vizamba (schema {found}; this version understands up to {known})")]
    NewerSchema { found: u32, known: u32 },
    #[error("could not use the data folder: {0}")]
    Io(#[from] std::io::Error),
    #[error("import failed: {0}")]
    Import(String),
}

pub type Result<T> = std::result::Result<T, Error>;

/// redb has one error type per operation; all of them become `Error::Db` (and the
/// lock error becomes the dedicated `AlreadyOpen`).
macro_rules! from_redb {
    ($($t:ty),* $(,)?) => {$(
        impl From<$t> for Error {
            fn from(e: $t) -> Self {
                match redb::Error::from(e) {
                    redb::Error::DatabaseAlreadyOpen => Error::AlreadyOpen,
                    other => Error::Db(other.to_string()),
                }
            }
        }
    )*};
}

from_redb!(
    redb::DatabaseError,
    redb::TransactionError,
    redb::TableError,
    redb::StorageError,
    redb::CommitError,
    redb::SetDurabilityError,
);
