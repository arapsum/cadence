//! Versioned JSON backups, validated before any timetable is replaced.

use std::{
    fs::File,
    io::{self, Read, Write},
    path::Path,
};

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::domain::{
    Category, Event, EventDraft, RecurrenceException, RecurrenceExceptionKind, RecurrenceRule,
    RecurrenceSeries, ReminderOffset, Settings, SnapInterval, TimeZoneId, WeekdaySet,
};

use super::{
    AppearancePreferences, InMemoryRepository, PersistenceSnapshot, StorageError,
    TimetableRepository,
};

/// The JSON backup format currently written and restored by Cadence.
pub const BACKUP_FORMAT_VERSION: u32 = 4;
/// Largest backup accepted for export, preview or restore (64 MiB).
pub const MAX_BACKUP_BYTES: usize = 64 * 1024 * 1024;
const TOO_LARGE: &str = "the file exceeds the 64 MiB backup limit";

#[derive(Deserialize, Serialize)]
struct BackupFile<T, V> {
    format_version: u32,
    application_version: V,
    exported_at: Timestamp,
    data: T,
}

/// A complete backup whose entities and references have passed validation.
///
/// This type cannot be constructed by deserializing unchecked domain objects.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct ValidatedBackup {
    application_version: String,
    exported_at: Timestamp,
    data: PersistenceSnapshot,
}

impl ValidatedBackup {
    /// Parses a current-format JSON backup and validates every persisted entity.
    ///
    /// Existing schedule overlaps are preserved for explicit repair, just as they are on load.
    ///
    /// # Errors
    /// Returns an error for oversized, malformed, unsupported, or invalid backups.
    pub fn from_json(contents: &str) -> Result<Self, StorageError> {
        #[derive(Deserialize)]
        struct Header {
            format_version: u32,
        }
        check_backup_size(contents.len())?;
        let header: Header = serde_json::from_str(contents).map_err(invalid_backup)?;
        if header.format_version != BACKUP_FORMAT_VERSION {
            return Err(invalid_backup(format!(
                "backup format {} is unsupported; this build restores format {BACKUP_FORMAT_VERSION}",
                header.format_version
            )));
        }
        let file: BackupFile<PersistenceSnapshot, String> =
            serde_json::from_str(contents).map_err(invalid_backup)?;
        if file.application_version.trim().is_empty() {
            return Err(invalid_backup("the application version is missing"));
        }
        Ok(Self {
            application_version: file.application_version,
            exported_at: file.exported_at,
            data: validate_snapshot(file.data)?,
        })
    }

    /// Returns the version of Cadence that created the backup.
    #[must_use]
    pub fn application_version(&self) -> &str {
        &self.application_version
    }

    /// Returns the backup's original export time.
    #[must_use]
    pub const fn exported_at(&self) -> Timestamp {
        self.exported_at
    }

    /// Returns the validated state, suitable for a restore summary.
    #[must_use]
    pub const fn snapshot(&self) -> &PersistenceSnapshot {
        &self.data
    }
}

pub(super) fn read_backup(path: &Path) -> Result<ValidatedBackup, StorageError> {
    let file = File::open(path).map_err(|error| StorageError::Io(error.to_string()))?;
    let mut contents = Vec::new();
    file.take((MAX_BACKUP_BYTES + 1) as u64)
        .read_to_end(&mut contents)
        .map_err(|error| StorageError::Io(error.to_string()))?;
    check_backup_size(contents.len())?;
    let contents = std::str::from_utf8(&contents).map_err(invalid_backup)?;
    ValidatedBackup::from_json(contents)
}

pub(super) fn check_backup_size(bytes: usize) -> Result<(), StorageError> {
    if bytes > MAX_BACKUP_BYTES {
        return Err(invalid_backup(TOO_LARGE));
    }
    Ok(())
}

// Stop the encoder at the limit, including any JSON escaping and pretty-print whitespace.
struct BackupBuffer {
    bytes: Vec<u8>,
    remaining: usize,
}

impl Write for BackupBuffer {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.len() > self.remaining {
            return Err(io::Error::new(io::ErrorKind::FileTooLarge, TOO_LARGE));
        }
        self.bytes.extend_from_slice(bytes);
        self.remaining -= bytes.len();
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

pub(super) fn serialize_backup(data: &PersistenceSnapshot) -> Result<String, StorageError> {
    validate_preferences(data)?;
    let mut output = BackupBuffer {
        bytes: Vec::new(),
        remaining: MAX_BACKUP_BYTES,
    };
    serde_json::to_writer_pretty(
        &mut output,
        &BackupFile {
            format_version: BACKUP_FORMAT_VERSION,
            application_version: env!("CARGO_PKG_VERSION"),
            exported_at: Timestamp::now(),
            data,
        },
    )
    .map_err(invalid_backup)?;
    String::from_utf8(output.bytes).map_err(invalid_backup)
}

fn invalid_backup(error: impl std::fmt::Display) -> StorageError {
    StorageError::InvalidBackup(error.to_string())
}

fn validate_snapshot(mut data: PersistenceSnapshot) -> Result<PersistenceSnapshot, StorageError> {
    let settings = &data.settings;
    data.settings = Settings::new(
        settings.week_starts_on(),
        settings.clock_format(),
        TimeZoneId::new(settings.time_zone().as_str()).map_err(invalid_backup)?,
        SnapInterval::new(settings.snap_interval().minutes()).map_err(invalid_backup)?,
        settings.day_start(),
        settings.day_end(),
    )
    .map_err(invalid_backup)?;
    for category in &mut data.categories {
        *category = Category::new(
            category.id(),
            category.name(),
            category.color_token(),
            category.is_visible(),
        )
        .map_err(invalid_backup)?;
    }
    for event in &mut data.events {
        validate_reminder(&event.draft())?;
        *event = Event::from_persisted(
            event.id(),
            event.draft(),
            event.created_at(),
            event.updated_at(),
        )
        .map_err(invalid_backup)?;
    }
    for series in &mut data.recurrence_series {
        validate_reminder(&series.template())?;
        if let RecurrenceRule::Weekly(days) = series.rule() {
            WeekdaySet::from_bits(days.bits()).map_err(invalid_backup)?;
        }
        *series = RecurrenceSeries::from_persisted(
            series.id(),
            series.template(),
            series.rule(),
            series.ends_on(),
            series.created_at(),
            series.updated_at(),
        )
        .map_err(invalid_backup)?;
    }
    let series_by_id = data
        .recurrence_series
        .iter()
        .map(|series| (series.id(), series))
        .collect::<std::collections::HashMap<_, _>>();
    for exception in &mut data.recurrence_exceptions {
        let series = series_by_id
            .get(&exception.series_id())
            .filter(|series| series.contains_date(exception.original_date()))
            .ok_or_else(|| invalid_backup("an exception has no matching series occurrence"))?;
        if let RecurrenceExceptionKind::Modified(draft) = exception.kind() {
            validate_reminder(draft)?;
            *exception = RecurrenceException::modified(
                exception.series_id(),
                exception.original_date(),
                draft.clone(),
                series.updated_at(),
            )
            .map_err(invalid_backup)?;
        }
    }
    validate_preferences(&data)?;
    // This checks duplicate identifiers/names and every foreign key without expanding routines.
    InMemoryRepository::from_snapshot(&data)
        .and_then(|repository| repository.snapshot())
        .map_err(invalid_backup)
}

fn validate_preferences(data: &PersistenceSnapshot) -> Result<(), StorageError> {
    let appearance = &data.preferences.appearance;
    if !AppearancePreferences::FONT_SIZES.contains(&appearance.font_size)
        || appearance.font_family.trim().is_empty()
        || appearance.light_theme.trim().is_empty()
        || appearance.dark_theme.trim().is_empty()
    {
        return Err(invalid_backup("the appearance preferences are invalid"));
    }
    if let Some(id) = data.preferences.category_filter
        && !data.categories.iter().any(|category| category.id() == id)
    {
        return Err(invalid_backup(
            "the category filter references a missing category",
        ));
    }
    Ok(())
}

fn validate_reminder(draft: &EventDraft) -> Result<(), StorageError> {
    if let Some(reminder) = draft.reminder {
        ReminderOffset::new(reminder.minutes()).map_err(invalid_backup)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{BackupBuffer, MAX_BACKUP_BYTES, TOO_LARGE, check_backup_size};

    #[test]
    fn backup_limit_counts_encoded_bytes_and_allows_an_exact_fit() {
        check_backup_size(MAX_BACKUP_BYTES).unwrap();
        assert!(check_backup_size(MAX_BACKUP_BYTES + 1).is_err());

        // Two UTF-8 bytes, a two-byte escaped newline and the two surrounding quotes.
        let mut output = BackupBuffer {
            bytes: Vec::new(),
            remaining: 6,
        };
        serde_json::to_writer_pretty(&mut output, "é\n").unwrap();
        assert_eq!(output.bytes, "\"é\\n\"".as_bytes());
        output.bytes.clear();
        output.remaining = 5;
        let error = serde_json::to_writer_pretty(&mut output, "é\n").unwrap_err();
        assert!(error.to_string().contains(TOO_LARGE));
    }
}
