# Changelog

All notable Cadence releases are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and releases use
[Semantic Versioning](https://semver.org/).

## [Unreleased]

No unreleased changes yet.

## [0.1.13] - 2026-12-25

This release includes the backup and reliability changes from 0.1.12,
which was not published.

### Added

- Cadence keeps the first successful automatic backup on each day you save
  changes (UTC). Use **… → Reveal data folder** to find the seven most
  recent daily copies in `cadence.sqlite3.backups`. If a copy fails, your
  changes stay saved and Cadence retries on the next save.

### Fixed

- Pausing as you start to move or resize an event no longer jumps to the
  beginning of the calendar grid. Dragging near an edge scrolls toward it.
- A second Cadence session cannot write to or archive an open timetable.
  Quit the original session from the tray and choose **Retry**.
- If Cadence cannot locate your data folder, it explains how to set one
  instead of creating a separate timetable in the working directory.
- JSON exports require a new filename and respect the same 64 MiB limit as
  restore. A restore stops if Cadence cannot save a usable safety copy.
- Undo and redo keep unrelated changes to appearance, notifications,
  reduced motion and the selected category.

### Upgrade notes

Quit the previous version from the tray before upgrading. Cadence still uses
database schema 6 and JSON backup format 4. Automatic copies are stored
locally; keep a separate backup on another device.

## [0.1.11] - 2026-12-23

Cadence now connects your task list to your calendar. Drag a task onto the
week, compare its dates with your original plan on the Gantt chart, then
see how much time remains in your weekly budget.

### Added

- **Calendar views.** Browse a month, create an event on a date or open
  its Day plan. Compare durations on a one-day or seven-day Gantt chart.
  All-day and multi-day events have their own lane.
- **Task inbox.** Capture work before scheduling it. Set priorities,
  deadlines and checklist steps. Drag tasks into Week or Day, then complete
  or reopen them without losing the scheduled blocks.
- **Project planning.** Add milestones, link dependent tasks and see
  scheduling warnings. Save a named baseline to compare start times,
  finishes and durations after a change.
- **Availability.** Find openings across all categories, set working hours
  and days off, and allow time between events. Mark all-day events free
  or busy to control whether they block suggestions.
- **Faster scheduling.** Reuse event templates, change the category of
  several events or copy a schedule to a new date. Undo a batch in one step.
- **Navigation and search.** Jump to a date, switch views with keyboard
  shortcuts, save filters and search Agenda with time totals by category.
- **Weekly reports.** Review scheduled time by day and category, set weekly
  budgets and export the week to CSV. Reports include hidden categories.
- **Calendar exchange and recovery.** Export iCalendar files or review
  duplicates and conflicts before importing selected events. Preview a
  JSON backup before restoring it. Cadence saves a copy of the current
  timetable before replacement.

### Changed

- The desktop app now uses GPUI 0.3.0 from crates.io and GPUI Kit 1.1.0.
  Building from source uses Rust 1.100.1.

### Fixed

- On GNOME Wayland, **Show Cadence** and reminder actions can bring a
  minimized calendar back into view. Opening the window again preserves
  the current timetable and undo history.
- Moving a recurring occurrence outside the visible dates no longer leaves
  a duplicate on its original date.
- SQLite and in-memory backups now keep records in a consistent order.

### Upgrade notes

The package supports Ubuntu 26.04 LTS on x86_64 with Wayland. Before
upgrading, use **Export backup** in the toolbar menu and quit Cadence from
the tray. The first launch upgrades the local database to schema 6.
Cadence 0.1.10 cannot open the upgraded database. This release can restore
format 4 JSON backups from 0.1.10.

See the [user guide](https://github.com/arapsum/cadence/blob/v0.1.11/docs/USER_GUIDE.md)
for installation instructions, examples and shortcuts.

## [0.1.10] - 2026-09-01

### Added

- Keep the main Week window available from the Linux tray after its close
  control is pressed, with a fresh window restored by **Show Cadence**.

### Changed

- Use a responsive three-column Themes catalog at normal Settings widths,
  collapsing to two or one column for smaller windows.
- Reduce the shared main and Settings title toolbar to 32 px. Minimize still
  minimizes to the dock, while Settings close only removes the Settings
  window.

### Fixed

- Route native and title-bar main-window close requests through the same
  save-aware lifecycle so an in-progress persistence write cannot be lost.

## [0.1.9] - 2026-09-01

### Changed

- Render the Week timetable on a true half-hour grid: full-hour boundaries stay
  prominent, while subtle half-hour dividers improve time placement without
  adding visual noise.
- Start Week with today in the leftmost column and keep the following six days
  visible. Previous and Next now advance the rolling window by exactly seven
  days, preserving the selected day’s relative position.

### Fixed

- Align event cards with the half-hour grid so event start times and durations
  render at their correct positions.

## [0.1.8] - 2026-08-28

### Fixed

- Make Linux tray shutdown deterministic while preserving orderly application
  lifecycle and local data safety.

### Changed

- Align release validation, tagged-binary identity, and documented package
  verification with the reproducible release contract.
- Add regression coverage for audited editor, viewport, persistence, recovery,
  recurrence, appearance, and startup behavior.


## [0.1.7] - 2026-08-27

### Added

- Make desktop reminders actionable: notification text now includes the event
  category, date, and start time, and opening a reminder restores Cadence to
  the exact Day plan and event.
- Add Vim-style Week viewport navigation: `h` and `l` slide the seven-day
  window by one day, while `j` and `k` scroll the time grid by one hour.
- Keep Cadence running when its window is minimized and expose a Linux
  StatusNotifier tray menu for restoring or quitting the application.

### Fixed

- Remove internal occurrence identifiers from user-visible notification bodies.
- Preserve reminder delivery while the main window is minimized.

## [0.1.6] - 2026-08-27

### Added

- Keep Week as a seven-day viewport while allowing continuous horizontal
  scrolling through a buffered timeline; the date range follows the viewport
  instead of staying fixed to one calendar week.
- Split Settings into Themes and Typography pages with searchable catalogs,
  light/dark/system controls, and a Termy-inspired hierarchy.
- Preview a theme or font globally on hover or keyboard focus; click, Enter, or
  Space commits the choice, while leaving or closing Settings restores the
  committed appearance.

### Fixed

- Keep the selected week aligned after surface resize and preserve the rolling
  window during persistence rollback.

## [0.1.5] - 2026-08-27

### Changed

- Make category colours follow the active theme across event cards, indicators,
  filters, summaries, and category settings while preserving saved category
  assignments.
- Derive category surfaces, borders, and indicators from semantic theme colours
  with contrast safeguards for readable text and controls.

## [0.1.4] - 2026-08-26

### Added

- Open application preferences in a dedicated, single-instance Settings window
  that stays synchronized with the main calendar and closes with it.

### Changed

- Reduce the shared main and Settings title toolbar height for a more compact
  workspace.

## [0.1.3] - 2026-08-26

### Changed

- Make Week the sole persistent calendar workspace and open an interactive Day
  plan sheet when a weekday header is selected.

### Fixed

- Ensure the Week workspace and Day plan sheet surfaces fill their available
  height.

## [0.1.2] - 2026-08-24

### Added

- Select multiple visible events and delete them as one undoable operation;
  recurring selections cancel only their chosen dates.
- Start or toggle bulk event selection with Cmd/Ctrl+Left Click.

### Changed

- Make weekly recurrence date-aware by defaulting to the event's weekday (for
  example, “Weekly on Monday”) while retaining custom weekday selections.

## [0.1.1] - 2026-08-23

### Fixed

- Give the week overview more space than the day plan in the initial split-view
  layout.

## [0.1.0] - 2026-08-22

### Added

- Day and Week timetable views with independent scrolling and category filters.
- Event creation, editing, inspection, duplication, deletion, drag-and-resize,
  conflict validation, and bounded session undo/redo.
- Daily, weekday, and weekly recurring events with end dates and scoped edits.
- Local SQLite persistence with schema migrations, recovery for unreadable
  databases, JSON backup export, and data-folder reveal.
- Category management, appearance preferences, GPUI themes, and font controls.
- A live Now / Next sidebar summary, Agenda sheet, per-event reminders, and
  opt-in desktop notifications while Cadence is running.
- Native client decorations, a Cadence application icon, About dialog, version
  output, desktop metadata, and an Ubuntu x86_64 Debian package.

### Notes

- The first release supports Ubuntu 26.04 LTS on x86_64 in a Wayland session.
- X11, macOS, Windows, mobile platforms, and in-app updates are not supported.
