//! Create-only manual exports, pre-restore safety copies and daily local backups.

use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

use jiff::civil::Date;
use uuid::Uuid;

use super::StorageSnapshot;
use crate::store::{
    StorageError,
    backup::{check_backup_size, read_backup, serialize_backup},
};

const RETAIN_DAYS: usize = 7;

fn io_error(path: &Path) -> impl FnOnce(io::Error) -> StorageError {
    move |error| StorageError::Io(format!("{}: {error}", path.display()))
}

fn parent(path: &Path) -> &Path {
    path.parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
}

// Resolve aliases even for a journal or lock that doesn't exist yet. Never follow a
// destination's final symlink: create-only publication rejects that entry as occupied.
fn resolve_parent(path: &Path) -> Result<PathBuf, StorageError> {
    // `file_name` strips a trailing separator or `/.`; don't turn those into a file.
    let name = path
        .file_name()
        .filter(|name| {
            path.as_os_str()
                .as_encoded_bytes()
                .ends_with(name.as_encoded_bytes())
        })
        .ok_or_else(|| StorageError::Io("choose a new backup filename".to_owned()))?;
    let directory = parent(path);
    Ok(fs::canonicalize(directory)
        .map_err(io_error(directory))?
        .join(name))
}

fn protected(database: &Path, destination: &Path) -> bool {
    let suffix = destination
        .as_os_str()
        .as_encoded_bytes()
        .strip_prefix(database.as_os_str().as_encoded_bytes());
    matches!(
        suffix,
        Some(b"" | b"-journal" | b"-shm" | b"-wal" | b".lock")
    )
}

pub(super) fn write_backup_atomically(
    database: &Path,
    destination: &Path,
    contents: &str,
) -> Result<(), StorageError> {
    check_backup_size(contents.len())?;
    let destination = resolve_parent(destination)?;
    let source = resolve_parent(database)?;
    let database = fs::canonicalize(&source).map_err(io_error(&source))?;
    if protected(&database, &destination) || protected(&source, &destination) {
        return Err(StorageError::Io(
            "choose a backup outside the active database and its journal, WAL and lock files"
                .to_owned(),
        ));
    }
    if destination.starts_with(database.with_added_extension("backups")) {
        return Err(StorageError::Io(
            "choose a location outside the automatic backup directory".to_owned(),
        ));
    }
    publish(&destination, contents)
}

fn publish(destination: &Path, contents: &str) -> Result<(), StorageError> {
    let temporary = destination.with_file_name(format!(".cadence-{}.tmp", Uuid::now_v7()));
    write_new(&temporary, destination, contents).map_err(|error| {
        if error.kind() == io::ErrorKind::AlreadyExists {
            StorageError::Io("backup file already exists; choose a new filename".to_owned())
        } else {
            io_error(destination)(error)
        }
    })
}

fn write_new(temporary: &Path, destination: &Path, contents: &str) -> io::Result<()> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    // Only clean up a name we successfully created. Linking instead of renaming
    // publishes the synced file atomically without replacing even a dangling symlink.
    let mut file = options.open(temporary)?;
    let result = file
        .write_all(contents.as_bytes())
        .and_then(|()| file.sync_all())
        .and_then(|()| fs::hard_link(temporary, destination));
    let cleanup = fs::remove_file(temporary);
    result?;
    cleanup?;
    sync_directory(parent(destination))
}

fn sync_directory(directory: &Path) -> io::Result<()> {
    #[cfg(unix)]
    fs::File::open(directory)?.sync_all()?;
    Ok(())
}

pub(super) fn automatic_backup(
    database: &Path,
    snapshot: &StorageSnapshot,
    day: Date,
) -> Result<(), StorageError> {
    let database = fs::canonicalize(database).map_err(io_error(database))?;
    let directory = database.with_added_extension("backups");
    match fs::create_dir(&directory) {
        Ok(()) => sync_directory(parent(&directory)).map_err(io_error(&directory))?,
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            // Never follow a symlink to another directory when rotating files.
            if !fs::symlink_metadata(&directory)
                .map_err(io_error(&directory))?
                .is_dir()
            {
                return Err(StorageError::Io(format!(
                    "{} must be a real backup directory",
                    directory.display()
                )));
            }
        }
        Err(error) => return Err(io_error(&directory)(error)),
    }
    let destination = directory.join(daily_name(day));
    match fs::symlink_metadata(&destination) {
        Ok(metadata) if metadata.is_file() => {
            // A restart (or an interrupted rotation) must retain today's first save.
            read_backup(&destination)?;
            sync_directory(&directory).map_err(io_error(&directory))?;
        }
        Ok(_) => {
            return Err(StorageError::Io(format!(
                "{} is not a regular backup file",
                destination.display()
            )));
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            publish(&destination, &serialize_backup(snapshot)?)?;
        }
        Err(error) => return Err(io_error(&destination)(error)),
    }
    rotate(&directory, day).map_err(io_error(&directory))
}

fn daily_name(day: Date) -> String {
    format!("cadence-auto-{day}.json")
}

fn daily_date(name: &str) -> Option<Date> {
    let day = name.strip_prefix("cadence-auto-")?.strip_suffix(".json")?;
    let date = day.parse::<Date>().ok()?;
    (day == date.to_string()).then_some(date)
}

fn rotate(directory: &Path, today: Date) -> io::Result<()> {
    let mut previous = Vec::new();
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        if let Some(day) = entry.file_name().to_str().and_then(daily_date)
            && day != today
            && entry.file_type()?.is_file()
        {
            previous.push(day);
        }
    }
    if previous.len() >= RETAIN_DAYS {
        // Always retain today's successful backup, even if the clock moved backwards.
        previous.sort_unstable();
        for &day in &previous[..=previous.len() - RETAIN_DAYS] {
            fs::remove_file(directory.join(daily_name(day)))?;
        }
        sync_directory(directory)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use jiff::civil::Date;
    use tempfile::tempdir;

    use super::{automatic_backup, daily_name, read_backup, write_backup_atomically, write_new};
    use crate::store::{InMemoryRepository, TimetableRepository};

    #[test]
    fn occupied_temporary_name_is_never_truncated_or_unlinked() {
        let root = tempdir().unwrap();
        let temporary = root.path().join("occupied");
        let destination = root.path().join("backup.json");
        fs::write(&temporary, "original").unwrap();
        assert!(write_new(&temporary, &destination, "new").is_err());
        assert_eq!(fs::read_to_string(temporary).unwrap(), "original");
        assert!(!destination.exists());
    }

    #[test]
    fn restart_preserves_first_save_and_rotates_only_after_success() {
        let root = tempdir().unwrap();
        let database = root.path().join("schedule.db");
        fs::File::create(&database).unwrap();
        let directory = root.path().join("schedule.db.backups");
        let day = |number| Date::new(2026, 12, number).unwrap();
        let backup = |number| directory.join(daily_name(day(number)));
        let first = InMemoryRepository::with_defaults().snapshot().unwrap();
        for number in 1..=7 {
            automatic_backup(&database, &first, day(number)).unwrap();
        }
        let mut changed = first.clone();
        changed.preferences.reduce_motion = !first.preferences.reduce_motion;
        automatic_backup(&database, &changed, day(7)).unwrap();
        assert_eq!(read_backup(&backup(7)).unwrap().snapshot(), &first);

        let manual = directory.join("cadence-auto-2026-11-30-copy.json");
        fs::write(&manual, "manual").unwrap();
        assert!(write_backup_atomically(&database, &backup(8), "manual").is_err());
        fs::write(backup(8), "damaged").unwrap();
        assert!(automatic_backup(&database, &changed, day(8)).is_err());
        assert_eq!(fs::read_to_string(backup(8)).unwrap(), "damaged");
        assert_eq!(read_backup(&backup(1)).unwrap().snapshot(), &first);

        fs::remove_file(backup(8)).unwrap();
        automatic_backup(&database, &changed, day(8)).unwrap();
        assert!(!backup(1).exists());
        for number in 2..=7 {
            assert_eq!(read_backup(&backup(number)).unwrap().snapshot(), &first);
        }
        assert_eq!(read_backup(&backup(8)).unwrap().snapshot(), &changed);
        assert_eq!(fs::read_to_string(manual).unwrap(), "manual");
    }

    #[cfg(unix)]
    #[test]
    fn rotation_never_follows_a_redirected_backup_directory() {
        use std::os::unix::fs::symlink;

        let root = tempdir().unwrap();
        let database = root.path().join("schedule.db");
        fs::File::create(&database).unwrap();
        symlink(root.path(), root.path().join("schedule.db.backups")).unwrap();
        let snapshot = InMemoryRepository::with_defaults().snapshot().unwrap();
        let day = Date::constant(2026, 12, 1);
        assert!(automatic_backup(&database, &snapshot, day).is_err());
        assert!(!root.path().join(daily_name(day)).exists());
    }
}
