//! Serialized background access to the `SQLite` repository.

mod exports;

use std::{
    fs::{self, File, TryLockError},
    path::{Path, PathBuf},
    thread,
};

use jiff::{Timestamp, civil::Date, tz::TimeZone};

use self::exports::{automatic_backup, write_backup_atomically};

use super::backup::{read_backup, serialize_backup};
use super::{PersistenceSnapshot, SqliteRepository, StorageError, ValidatedBackup};
use async_channel::{Receiver, Sender};

/// Snapshot returned by the storage worker.
pub type StorageSnapshot = PersistenceSnapshot;

/// Result of a committed restore, including the preserved previous timetable.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct RestoreResult {
    /// The newly committed timetable.
    pub snapshot: StorageSnapshot,
    /// JSON backup of the complete state immediately before the restore.
    pub previous_backup_path: PathBuf,
}

/// A successful database commit, independent of the optional recovery copy.
#[derive(Debug, Default)]
pub struct SaveResult {
    /// A failed automatic backup does not undo a committed save.
    pub backup_error: Option<StorageError>,
}

enum Command {
    Load {
        reply: Sender<Result<StorageSnapshot, StorageError>>,
    },
    Replace {
        snapshot: Box<StorageSnapshot>,
        reply: Sender<Result<SaveResult, StorageError>>,
    },
    Export {
        reply: Sender<Result<String, StorageError>>,
    },
    ExportToPath {
        path: PathBuf,
        reply: Sender<Result<(), StorageError>>,
    },
    PreviewBackup {
        path: PathBuf,
        reply: Sender<Result<ValidatedBackup, StorageError>>,
    },
    RestoreBackup {
        backup: Box<ValidatedBackup>,
        reply: Sender<Result<RestoreResult, StorageError>>,
    },
    ArchiveAndStartFresh {
        reply: Sender<Result<StorageSnapshot, StorageError>>,
    },
}

/// Cloneable client for the single-owner storage worker.
#[derive(Clone)]
pub struct StorageClient {
    sender: Sender<Command>,
    path: PathBuf,
}

impl std::fmt::Debug for StorageClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StorageClient")
            .field("path", &self.path)
            .finish_non_exhaustive()
    }
}

impl StorageClient {
    /// Starts a storage worker for `path`.
    ///
    /// # Parameters
    ///
    /// - `path`: `SQLite` database path owned by the worker.
    ///
    /// # Returns
    ///
    /// A client whose commands are serialized by one background thread.
    ///
    /// # Panics
    ///
    /// Panics when:
    ///
    /// - The operating system cannot create the worker thread.
    #[must_use]
    pub fn spawn(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        let (sender, receiver) = async_channel::unbounded();
        let worker_path = path.clone();
        thread::Builder::new()
            .name("cadence-storage".to_owned())
            .spawn(move || run_worker(&worker_path, &receiver))
            .expect("Cadence storage worker must start");
        Self { sender, path }
    }

    /// Returns the database path handled by this client.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Loads the complete persisted snapshot asynchronously.
    #[must_use]
    pub fn load(&self) -> Receiver<Result<StorageSnapshot, StorageError>> {
        let (reply, receiver) = async_channel::bounded(1);
        self.send(Command::Load { reply });
        receiver
    }

    /// Commits a complete snapshot atomically and reports any separate backup failure.
    #[must_use]
    pub fn replace(&self, snapshot: StorageSnapshot) -> Receiver<Result<SaveResult, StorageError>> {
        let (reply, receiver) = async_channel::bounded(1);
        self.send(Command::Replace {
            snapshot: Box::new(snapshot),
            reply,
        });
        receiver
    }

    /// Serializes one consistent snapshot as a versioned JSON backup.
    #[must_use]
    pub fn export_json(&self) -> Receiver<Result<String, StorageError>> {
        let (reply, receiver) = async_channel::bounded(1);
        self.send(Command::Export { reply });
        receiver
    }

    /// Serializes one consistent snapshot and atomically creates a new JSON backup.
    ///
    /// The complete export, including file creation, syncing, and publication, runs on the
    /// storage worker so the application executor remains responsive while a backup is written.
    #[must_use]
    pub fn export_to_path(&self, path: impl Into<PathBuf>) -> Receiver<Result<(), StorageError>> {
        let (reply, receiver) = async_channel::bounded(1);
        self.send(Command::ExportToPath {
            path: path.into(),
            reply,
        });
        receiver
    }

    /// Reads and validates a backup on the worker without changing the timetable.
    #[must_use]
    pub fn preview_backup(
        &self,
        path: impl Into<PathBuf>,
    ) -> Receiver<Result<ValidatedBackup, StorageError>> {
        let (reply, receiver) = async_channel::bounded(1);
        self.send(Command::PreviewBackup {
            path: path.into(),
            reply,
        });
        receiver
    }

    /// Backs up the current timetable, then replaces it in one transaction.
    ///
    /// Restores exactly the data that was previewed, even if the source file changes.
    /// A failed safety-backup write or database transaction leaves the timetable intact.
    #[must_use]
    pub fn restore_backup(
        &self,
        backup: ValidatedBackup,
    ) -> Receiver<Result<RestoreResult, StorageError>> {
        let (reply, receiver) = async_channel::bounded(1);
        self.send(Command::RestoreBackup {
            backup: Box::new(backup),
            reply,
        });
        receiver
    }

    /// Archives the unreadable database and initializes a new one.
    #[must_use]
    pub fn archive_and_start_fresh(&self) -> Receiver<Result<StorageSnapshot, StorageError>> {
        let (reply, receiver) = async_channel::bounded(1);
        self.send(Command::ArchiveAndStartFresh { reply });
        receiver
    }

    fn send(&self, command: Command) {
        let _ = self.sender.send_blocking(command);
    }
}

struct Worker<'a> {
    path: &'a Path,
    repository: Option<SqliteRepository>,
    // Keep ownership across failed opens and archival, not just while SQLite is open.
    lock: Option<File>,
    backed_up: Option<Date>,
}

impl Worker<'_> {
    fn acquire(&mut self) -> Result<(), StorageError> {
        if self.lock.is_some() {
            return Ok(());
        }
        let io = |error: std::io::Error| StorageError::Io(error.to_string());
        if let Some(parent) = self.path.parent().filter(|p| !p.as_os_str().is_empty()) {
            fs::create_dir_all(parent).map_err(io)?;
        }
        let mut lock_path = match fs::canonicalize(self.path) {
            Ok(path) => path.into_os_string(),
            Err(error)
                if error.kind() == std::io::ErrorKind::NotFound && !self.path.is_symlink() =>
            {
                self.path.as_os_str().to_owned()
            }
            Err(error) => return Err(io(error)),
        };
        lock_path.push(".lock");
        // Never unlink the lock file: simultaneous opens must lock the same inode.
        let lock = File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(lock_path)
            .map_err(io)?;
        lock.try_lock().map_err(|error| match error {
            TryLockError::WouldBlock => StorageError::InUse,
            TryLockError::Error(error) => io(error),
        })?;
        self.lock = Some(lock);
        Ok(())
    }

    fn repository(&mut self) -> Result<&mut SqliteRepository, StorageError> {
        if self.repository.is_none() {
            self.acquire()?;
            self.repository = Some(SqliteRepository::open(self.path)?);
        }
        Ok(self.repository.as_mut().expect("repository opened above"))
    }

    fn save(&mut self, snapshot: &StorageSnapshot) -> Result<SaveResult, StorageError> {
        self.repository()?.replace_snapshot(snapshot)?;
        let day = Timestamp::now().to_zoned_datetime(TimeZone::UTC).date();
        if self.backed_up != Some(day) {
            if let Err(error) = automatic_backup(self.path, snapshot, day) {
                return Ok(SaveResult {
                    backup_error: Some(error),
                });
            }
            self.backed_up = Some(day);
        }
        Ok(SaveResult::default())
    }

    fn archive(&mut self) -> Result<StorageSnapshot, StorageError> {
        self.acquire()?;
        self.repository = None;
        let archive = self
            .path
            .with_file_name(format!("cadence-recovery-{}", uuid::Uuid::now_v7()));
        fs::create_dir(&archive).map_err(|error| StorageError::Io(error.to_string()))?;
        move_if_exists(self.path, &archive.join("cadence.sqlite3"))?;
        let mut journal = self.path.as_os_str().to_owned();
        journal.push("-journal");
        move_if_exists(
            Path::new(&journal),
            &archive.join("cadence.sqlite3-journal"),
        )?;
        self.repository()?.load_snapshot()
    }

    fn export(&mut self) -> Result<String, StorageError> {
        serialize_backup(&self.repository()?.load_snapshot()?)
    }
}

fn run_worker(path: &Path, receiver: &Receiver<Command>) {
    let mut worker = Worker {
        path,
        repository: None,
        lock: None,
        backed_up: None,
    };
    while let Ok(command) = receiver.recv_blocking() {
        match command {
            Command::Load { reply } => {
                let result = worker
                    .repository()
                    .and_then(|repository| repository.load_snapshot());
                let _ = reply.send_blocking(result);
            }
            Command::Replace { snapshot, reply } => {
                let result = worker.save(&snapshot);
                let _ = reply.send_blocking(result);
            }
            Command::Export { reply } => {
                let result = worker.export();
                let _ = reply.send_blocking(result);
            }
            Command::ExportToPath {
                path: destination,
                reply,
            } => {
                let result = worker
                    .export()
                    .and_then(|contents| write_backup_atomically(path, &destination, &contents));
                let _ = reply.send_blocking(result);
            }
            Command::PreviewBackup { path, reply } => {
                let _ = reply.send_blocking(read_backup(&path));
            }
            Command::RestoreBackup { backup, reply } => {
                let result = worker
                    .repository()
                    .and_then(|repository| restore_backup(path, repository, &backup));
                let _ = reply.send_blocking(result);
            }
            Command::ArchiveAndStartFresh { reply } => {
                let result = worker.archive();
                let _ = reply.send_blocking(result);
            }
        }
    }
}

fn restore_backup(
    path: &Path,
    repository: &mut SqliteRepository,
    backup: &ValidatedBackup,
) -> Result<RestoreResult, StorageError> {
    let previous = serialize_backup(&repository.load_snapshot()?)?;
    let previous_backup_path = path.with_file_name(format!(
        "cadence-before-restore-{}.json",
        uuid::Uuid::now_v7()
    ));
    write_backup_atomically(path, &previous_backup_path, &previous)?;
    repository.replace_snapshot(backup.snapshot())?;
    Ok(RestoreResult {
        snapshot: backup.snapshot().clone(),
        previous_backup_path,
    })
}

fn move_if_exists(source: &Path, destination: &Path) -> Result<(), StorageError> {
    if source.exists() {
        fs::rename(source, destination).map_err(|error| StorageError::Io(error.to_string()))?;
    }
    Ok(())
}
