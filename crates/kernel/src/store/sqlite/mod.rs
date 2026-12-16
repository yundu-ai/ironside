mod compact;
mod queries;
mod schema;
mod snapshots;
#[cfg(test)]
mod tests;

use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use ironside_core::agent::{ActionLogEntry, LogicalTick, Revision};
use ironside_core::semantic::SemanticTree;
use rusqlite::{Connection, ErrorCode, ffi};

use super::{
    CompactionPolicy, CompactionReport, EventStore, KernelStore, PatchRange, SnapshotRecord,
    SnapshotStore, StoreError, StoreMetadata,
};

pub use schema::CURRENT_SCHEMA_VERSION;

const SQLITE_HEADER_MAGIC: &[u8; 16] = b"SQLite format 3\0";
const SQLITE_HEADER_SIZE: usize = 100;

/// SQLite `PRAGMA synchronous` durability mode under WAL journaling.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum SqliteSynchronous {
    /// Crash-safe under WAL mode without fsyncing every transaction.
    #[default]
    Normal,
    /// Full fsync on every commit for maximum durability.
    Full,
    /// Disables synchronous flushing; safe only for ephemeral or disposable test databases.
    Off,
}

impl SqliteSynchronous {
    pub const fn as_pragma_str(self) -> &'static str {
        match self {
            Self::Normal => "NORMAL",
            Self::Full => "FULL",
            Self::Off => "OFF",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SqliteStoreConfig {
    pub synchronous: SqliteSynchronous,
    pub busy_timeout_ms: u64,
    pub integrity_check_on_open: bool,
}

impl Default for SqliteStoreConfig {
    fn default() -> Self {
        Self {
            synchronous: SqliteSynchronous::Normal,
            busy_timeout_ms: 5_000,
            integrity_check_on_open: true,
        }
    }
}

impl SqliteStoreConfig {
    pub fn with_synchronous(mut self, synchronous: SqliteSynchronous) -> Self {
        self.synchronous = synchronous;
        self
    }

    pub fn with_busy_timeout_ms(mut self, busy_timeout_ms: u64) -> Self {
        self.busy_timeout_ms = busy_timeout_ms;
        self
    }

    pub fn with_integrity_check_on_open(mut self, enabled: bool) -> Self {
        self.integrity_check_on_open = enabled;
        self
    }
}

/// Single-writer transactional `KernelStore` backed by SQLite in WAL mode.
#[derive(Debug)]
pub struct SqliteKernelStore {
    conn: Connection,
    path: Option<PathBuf>,
    config: SqliteStoreConfig,
}

impl SqliteKernelStore {
    pub fn open(path: impl AsRef<Path>, config: SqliteStoreConfig) -> Result<Self, StoreError> {
        let path_buf = path.as_ref().to_path_buf();
        validate_existing_file(&path_buf)?;

        let mut conn =
            Connection::open(&path_buf).map_err(|err| map_sqlite_err(err, Some(&path_buf)))?;
        configure_and_verify(&mut conn, Some(&path_buf), &config)?;

        Ok(Self {
            conn,
            path: Some(path_buf),
            config,
        })
    }

    pub fn open_in_memory(config: SqliteStoreConfig) -> Result<Self, StoreError> {
        let mut conn = Connection::open_in_memory().map_err(|err| map_sqlite_err(err, None))?;
        configure_and_verify(&mut conn, None, &config)?;

        Ok(Self {
            conn,
            path: None,
            config,
        })
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub fn config(&self) -> &SqliteStoreConfig {
        &self.config
    }

    /// Returns the database's `PRAGMA user_version` schema revision.
    pub fn schema_version(&self) -> Result<u32, StoreError> {
        schema::read_user_version(&self.conn, self.path.as_deref())
    }

    /// Runs `PRAGMA wal_checkpoint(TRUNCATE)` to flush WAL frames into the main database file and truncate `-wal`.
    pub fn checkpoint_wal(&mut self) -> Result<(), StoreError> {
        self.conn
            .execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")
            .map_err(|err| map_sqlite_err(err, self.path.as_deref()))
    }
}

impl EventStore for SqliteKernelStore {
    fn append(&mut self, entry: ActionLogEntry) -> Result<(), StoreError> {
        queries::append_entry(&mut self.conn, self.path.as_deref(), &entry)
    }

    fn entries(&self) -> Result<Vec<ActionLogEntry>, StoreError> {
        queries::load_entries(&self.conn, self.path.as_deref())
    }

    fn oldest_patch_base(&self) -> Result<Option<Revision>, StoreError> {
        queries::oldest_patch_base(&self.conn, self.path.as_deref())
    }

    fn patches_since(&self, since: Revision, current: Revision) -> Result<PatchRange, StoreError> {
        queries::patches_since(&self.conn, self.path.as_deref(), since, current)
    }

    fn prune_patches_before(&mut self, keep_from_revision: Revision) -> Result<usize, StoreError> {
        compact::prune_patches_only(&mut self.conn, self.path.as_deref(), keep_from_revision)
    }

    fn purge_entries_before(&mut self, keep_from_revision: Revision) -> Result<usize, StoreError> {
        compact::purge_entries_only(&mut self.conn, self.path.as_deref(), keep_from_revision)
    }
}

impl SnapshotStore for SqliteKernelStore {
    fn save_snapshot(&mut self, revision: Revision, tree: SemanticTree) -> Result<(), StoreError> {
        snapshots::save_snapshot(&mut self.conn, self.path.as_deref(), revision, &tree)
    }

    fn latest_snapshot(&self) -> Result<Option<(Revision, SemanticTree)>, StoreError> {
        snapshots::latest_snapshot(&self.conn, self.path.as_deref())
    }
}

impl KernelStore for SqliteKernelStore {
    fn load_metadata(&self) -> Result<Option<StoreMetadata>, StoreError> {
        queries::load_metadata(&self.conn, self.path.as_deref())
    }

    fn initialize(
        &mut self,
        meta: &StoreMetadata,
        initial: SnapshotRecord,
    ) -> Result<(), StoreError> {
        queries::initialize_store(&mut self.conn, self.path.as_deref(), meta, &initial)
    }

    fn commit_entry(
        &mut self,
        entry: ActionLogEntry,
        meta: &StoreMetadata,
        snapshot: Option<SnapshotRecord>,
    ) -> Result<(), StoreError> {
        queries::commit_entry(
            &mut self.conn,
            self.path.as_deref(),
            &entry,
            meta,
            snapshot.as_ref(),
        )
    }

    fn latest_snapshot_record(&self) -> Result<Option<SnapshotRecord>, StoreError> {
        snapshots::latest_snapshot_record(&self.conn, self.path.as_deref())
    }

    fn latest_app_state_snapshot(&self) -> Result<Option<SnapshotRecord>, StoreError> {
        snapshots::latest_app_state_snapshot(&self.conn, self.path.as_deref())
    }

    fn compact(&mut self, policy: CompactionPolicy) -> Result<CompactionReport, StoreError> {
        compact::compact_store(&mut self.conn, self.path.as_deref(), policy)
    }

    fn import_entries(
        &mut self,
        meta: &StoreMetadata,
        entries: Vec<ActionLogEntry>,
    ) -> Result<usize, StoreError> {
        compact::import_entries(&mut self.conn, self.path.as_deref(), meta, &entries)
    }

    fn update_clock(&mut self, tick: LogicalTick) -> Result<(), StoreError> {
        queries::update_clock(&mut self.conn, self.path.as_deref(), tick)
    }
}

fn validate_existing_file(path: &Path) -> Result<(), StoreError> {
    let meta = match std::fs::metadata(path) {
        Ok(meta) => meta,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(err) => {
            return Err(StoreError::Io {
                path: Some(path.display().to_string()),
                message: err.to_string(),
            });
        }
    };

    if meta.is_dir() {
        return Err(StoreError::Io {
            path: Some(path.display().to_string()),
            message: "database path points to a directory".to_string(),
        });
    }

    let file_len = meta.len();
    if file_len == 0 {
        return Ok(());
    }

    let mut file = File::open(path).map_err(|err| StoreError::Io {
        path: Some(path.display().to_string()),
        message: err.to_string(),
    })?;

    let mut header = [0u8; SQLITE_HEADER_SIZE];
    let mut read_total = 0usize;
    while read_total < header.len() {
        let n = file
            .read(&mut header[read_total..])
            .map_err(|err| StoreError::Io {
                path: Some(path.display().to_string()),
                message: err.to_string(),
            })?;
        if n == 0 {
            break;
        }
        read_total += n;
    }

    if read_total < SQLITE_HEADER_MAGIC.len() || &header[..16] != SQLITE_HEADER_MAGIC {
        return Err(StoreError::Corruption {
            detail: format!(
                "file `{}` does not begin with valid 16-byte SQLite header magic",
                path.display()
            ),
        });
    }

    if read_total < SQLITE_HEADER_SIZE {
        return Err(StoreError::Corruption {
            detail: format!(
                "SQLite database `{}` is truncated ({read_total} bytes < {SQLITE_HEADER_SIZE}-byte header)",
                path.display()
            ),
        });
    }

    let raw_page_size = u16::from_be_bytes([header[16], header[17]]);
    let page_size: u64 = match raw_page_size {
        1 => 65_536,
        n if n >= 512 && n.is_power_of_two() => u64::from(n),
        other => {
            return Err(StoreError::Corruption {
                detail: format!(
                    "SQLite database `{}` has invalid page size {other} in header",
                    path.display()
                ),
            });
        }
    };

    if file_len < page_size || file_len % page_size != 0 {
        return Err(StoreError::Corruption {
            detail: format!(
                "SQLite database `{}` has truncated size {file_len} (not aligned to page size {page_size})",
                path.display()
            ),
        });
    }

    let declared_pages = u64::from(u32::from_be_bytes([
        header[28], header[29], header[30], header[31],
    ]));
    if declared_pages > 0 {
        let min_bytes = declared_pages.saturating_mul(page_size);
        if file_len < min_bytes {
            return Err(StoreError::Corruption {
                detail: format!(
                    "SQLite database `{}` is truncated ({file_len} bytes < declared {min_bytes} bytes)",
                    path.display()
                ),
            });
        }
    }

    Ok(())
}

fn configure_and_verify(
    conn: &mut Connection,
    path: Option<&Path>,
    config: &SqliteStoreConfig,
) -> Result<(), StoreError> {
    conn.execute_batch("PRAGMA foreign_keys = ON;")
        .map_err(|err| map_sqlite_err(err, path))?;

    conn.busy_timeout(Duration::from_millis(config.busy_timeout_ms))
        .map_err(|err| map_sqlite_err(err, path))?;

    let journal_mode: String = conn
        .query_row("PRAGMA journal_mode = WAL;", [], |row| row.get(0))
        .map_err(|err| map_sqlite_err(err, path))?;

    if path.is_some() && !journal_mode.eq_ignore_ascii_case("wal") {
        return Err(StoreError::Backend {
            code: None,
            reason: format!("expected SQLite journal_mode `wal`, got `{journal_mode}`"),
        });
    }

    conn.execute_batch(&format!(
        "PRAGMA synchronous = {};",
        config.synchronous.as_pragma_str()
    ))
    .map_err(|err| map_sqlite_err(err, path))?;

    if config.integrity_check_on_open {
        let mut stmt = conn
            .prepare("PRAGMA quick_check(1);")
            .map_err(|err| map_sqlite_err(err, path))?;
        let mut rows = stmt.query([]).map_err(|err| map_sqlite_err(err, path))?;
        let mut checked = false;
        while let Some(row) = rows.next().map_err(|err| map_sqlite_err(err, path))? {
            let status: String = row.get(0).map_err(|err| map_sqlite_err(err, path))?;
            checked = true;
            if !status.eq_ignore_ascii_case("ok") {
                return Err(StoreError::Corruption {
                    detail: format!("SQLite quick_check failed: {status}"),
                });
            }
        }
        if !checked {
            return Err(StoreError::Corruption {
                detail: "SQLite quick_check returned no result".to_string(),
            });
        }
    }

    schema::ensure_schema(conn, path)
}

pub(super) fn map_sqlite_err(err: rusqlite::Error, path: Option<&Path>) -> StoreError {
    match err {
        rusqlite::Error::SqliteFailure(sqlite_err, msg) => {
            let detail = msg.unwrap_or_else(|| sqlite_err.to_string());
            if matches!(
                sqlite_err.code,
                ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase
            ) || sqlite_err.extended_code == ffi::SQLITE_IOERR_SHORT_READ
            {
                return StoreError::Corruption { detail };
            }
            if matches!(
                sqlite_err.code,
                ErrorCode::CannotOpen
                    | ErrorCode::SystemIoFailure
                    | ErrorCode::DiskFull
                    | ErrorCode::ReadOnly
            ) {
                return StoreError::Io {
                    path: path.map(|p| p.display().to_string()),
                    message: detail,
                };
            }
            StoreError::Backend {
                code: Some(sqlite_err.extended_code),
                reason: detail,
            }
        }
        rusqlite::Error::InvalidPath(bad_path) => StoreError::Io {
            path: Some(bad_path.display().to_string()),
            message: "invalid SQLite database path".to_string(),
        },
        other => StoreError::Backend {
            code: None,
            reason: other.to_string(),
        },
    }
}
