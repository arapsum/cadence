# Cadence

Cadence is a local-first desktop timetable. Plan a day in detail, scan a month
of events or compare scheduled durations on a Gantt chart. Cadence uses Rust,
[GPUI 0.3.0](https://crates.io/crates/gpui/0.3.0) and
[GPUI Kit 1.1.0](https://github.com/longbridge/gpui-kit/releases/tag/v1.1.0).

The supported target is Ubuntu 26.04 LTS on x86_64 under Wayland. The
[first benchmark](docs/PLANNING.md) covers sixteen planning features and
compares GPUI libraries. The [second benchmark](docs/PLANNING_2.md) covers
twelve additions for task tracking, scheduling and weekly reports. The
[user guide](docs/USER_GUIDE.md) explains how to use Cadence 0.1.12.

## What it does

- Open the seven-day Week viewport with today in its leftmost column, scroll
  continuously through adjacent dates, and open any focused Day plan from its
  weekday header.
- Switch to **Month** to see the whole month, add events on a date or open a
  busy day from its **+N more** link.
- Compare scheduled events on a **Gantt** chart with one-day and seven-day
  scales. Select a row to inspect or edit that occurrence.
- Add all-day events and multi-day blocks across weeks with **Plan → New
  all-day event…**. Mark each one free or busy for scheduling suggestions.
- Set priorities, deadlines and checklists in the **Task inbox**. Drag a task
  onto Week or Day, or schedule it by date and time. Complete or reopen tasks
  while keeping their calendar history.
- Add milestone dates, link tasks and spot dependency problems in Gantt.
  Save a named baseline to compare start times, finishes and durations.
- Set working hours and days off, then find free time across all categories.
  Preview optional breaks and open the event editor at a suggested time.
- Reuse a timed event with **Plan → Event templates…**. Adjust the details
  before saving it on another date.
- Compare scheduled hours by day and category in **Plan → Weekly report…**.
  Set recurring weekly budgets and export the week’s totals to CSV.
- Jump to a date, return to today and recall saved filters that combine
  categories with words from event titles and notes.
- Search **Agenda** by title, notes, category, date or time. See the scheduled
  time per category for the matching events in the displayed range.
- Keep one timed event per interval across every category, with a fixed time
  gutter, sticky day headers, current-time treatment, and horizontal or
  vertical scrolling where needed.
- Create events from the toolbar or an empty time slot; inspect, edit,
  duplicate, delete, move, and resize them; undo or redo committed changes
  during the current session.
- Select timed events in Week or Day to change their category, copy a
  schedule to a new date or delete the selection. One Undo reverses a batch.
- Validate event titles, categories, time ranges, and schedule conflicts before
  changing the timetable. Adjacent end/start boundaries remain valid.
- Use pointer and keyboard interactions with light and dark themes.
- Drag event bodies across time and days, resize their start or end, preview
  snapped changes, and cancel an in-progress manipulation with Escape.
- Schedule Daily, Weekdays, or Weekly routines; weekly routines default to the
  event date's weekday (for example, “Weekly on Monday”) and can be customized
  to multiple weekdays with an optional inclusive end date. Edit or delete one
  occurrence or this and all following occurrences without expanding the series
  into copied rows.
- Store events, categories, settings, and calendar preferences locally with
  transactional writes and numbered schema migrations, including recurring
  series and per-occurrence exceptions.
- Manage custom categories and follow a compact Now / Next summary in the sidebar.
- Category colours adapt to the active light or dark theme, including event
  surfaces, borders, indicators, filters, and summaries.
- Set per-event reminders and opt into desktop notifications while Cadence is
  running; notification actions open the exact event. Closing the main window
  keeps Cadence in the Linux tray, while Minimize continues to minimize to the
  dock; **Show Cadence** restores the window and **Quit Cadence** exits.
  Operating-system notification permissions still apply.
- Choose a light, dark, or system appearance mode, a bundled GPUI theme, and
  the application font family and size from separate Themes and Typography
  settings pages. Hover or focus an option to preview it globally; click or
  press Enter/Space to commit, and leave Settings to restore the committed
  appearance.
- Import selected iCalendar events after reviewing duplicates, overlaps
  and unsupported entries. Export the calendar to a new `.ics` file.
- Keep seven daily recovery copies automatically, export or restore a JSON
  backup of the full plan and reveal the data folder from the toolbar.

## Screenshots

![Month calendar with example events and busy days](docs/screenshots/month-calendar.png)

*Select a date to open a Day plan or use its plus button to add an event.*

![Gantt showing linked tasks, multi-day reviews and a publication milestone](docs/screenshots/gantt-baseline.png)

*Follow the links between tasks. The gray marks show the original schedule
saved as “First draft”. Layout review has moved one day later.*

![Task inbox above the Week grid and all-day lane](docs/screenshots/task-inbox.png)

*Check priorities, deadlines and progress before dragging a task onto the grid.*

![Weekly report with daily hours and category budgets](docs/screenshots/weekly-report.png)

*Tuesday has seven hours scheduled. Planning is one hour over budget for
the week. Select a day to see its breakdown.*

![One-day Gantt view with event durations and a current-time line](docs/screenshots/gantt-day.png)

*The one-day scale makes short events easier to compare. The seven-day scale
shows the surrounding schedule.*

![Cadence week overview and focused day plan](docs/screenshots/week-overview.png)

*Open a focused day plan from any Week header without losing the surrounding
weekly context.*

![Cadence create event dialog](docs/screenshots/create-event-dialog.png)

*The Create Event dialog supports titles, notes, dates, time ranges, categories,
reminders, and recurrence.*

![Cadence appearance settings with the GPUI theme catalog](docs/screenshots/settings-appearance.png)

*Themes and Typography are separate settings pages; hovering or focusing an
option previews the global appearance before it is committed.*

## Requirements

The supported release and development baseline is Ubuntu 26.04 LTS on x86_64,
running a Wayland session. Cadence currently enables only the Wayland backend;
X11 support has not been enabled or tested. The repository pins Rust 1.100.1 in
`rust-toolchain.toml` for builds and CI.

Install Rust with [rustup](https://rustup.rs/):

```sh
rustup toolchain install 1.100.1 --profile minimal
rustup component add --toolchain 1.100.1 clippy rustfmt
```

On Ubuntu or Debian, install the compiler toolchain and native libraries used by
the current GPUI Wayland build:

```sh
sudo apt update
sudo apt install \
  build-essential clang cmake git pkg-config \
  libfontconfig-dev libglib2.0-dev libssl-dev libvulkan1 \
  libwayland-dev libx11-xcb-dev libxkbcommon-x11-dev libzstd-dev
```

A working Vulkan driver and Wayland compositor are runtime requirements. The
GPUI dependency graph is locked in `Cargo.lock`; use Cargo's `--locked` flag for
reproducible builds and automated checks.

## Run

From the repository root:

```sh
cargo run --locked
```

Use `cargo run --locked -- --version` to inspect the compiled version, commit,
and GPUI revision without opening a window.

## Install a release

Download the Ubuntu x86_64 package and `SHA256SUMS` from
[Cadence 0.1.12](https://github.com/arapsum/cadence/releases/tag/v0.1.12).
If upgrading, export a backup and quit Cadence from the tray first.
Run the following command in the download folder.

```sh
sha256sum -c SHA256SUMS && sudo apt install ./cadence_0.1.12_amd64.deb
```

The release target is Ubuntu 26.04 LTS on Wayland. See the [user guide](docs/USER_GUIDE.md)
for the day-to-day workflow and [release procedure](docs/RELEASING.md) for
package verification.

The first build downloads the locked dependencies from crates.io. Later builds
reuse Cargo’s cache.

## Workspace structure

Cadence is split into three crates with one-way dependencies:

- `crates/core` — GPUI-free domain types, calendar geometry, editor rules, and
  local persistence. Its integration tests exercise the application data model
  without opening a window.
- `crates/ui` — GPUI views, application state, interactions, dialogs, themes,
  and reusable timetable components.
- `crates/desktop` — the native binary named `cadence`; it owns platform
  startup, app identity, window options, and mounts the UI crate.

The default workspace member is `cadence-desktop`, so `cargo run --locked`
continues to launch the desktop application from the repository root.

## Keyboard shortcuts

| Action | Shortcut |
| --- | --- |
| Switch to Week, Month or Gantt | Cmd/Ctrl+1, Cmd/Ctrl+2, Cmd/Ctrl+3 |
| Choose a date | Cmd/Ctrl+G |
| Search the displayed dates in Agenda | Cmd/Ctrl+F |
| Find free time | Cmd/Ctrl+Shift+F |
| Move between dates in Month | Arrow keys, Home or End |
| Open a Day plan | Click a date or weekday header, or press Enter/Space when focused |
| Previous or next period | Alt+Left / Alt+Right |
| Slide the Week window by one day | `h` / `l` |
| Scroll the Week time grid by one hour | `j` / `k` |
| Go to today | Cmd/Ctrl+T |
| Create an event | Cmd/Ctrl+N |
| Start or toggle event selection | Cmd/Ctrl+Left Click |
| Select all visible events (selection mode) | Cmd/Ctrl+A |
| Delete selected events (selection mode) | Delete / Backspace |
| Cancel event selection | Escape |
| Undo the latest change | Cmd/Ctrl+Z |
| Redo the latest change | Cmd/Ctrl+Shift+Z or Ctrl+Y |

Previous and next move by the displayed period. Month steps by one month.
Week steps by seven days. Gantt steps by its selected scale. The h, j, k and l
bindings move the focused Week viewport without changing the selected event.

## Local data

On Linux, Cadence stores its database at:

```text
$CADENCE_DATA_DIR/cadence.sqlite3
```

when `CADENCE_DATA_DIR` is set. Otherwise it uses
`$XDG_DATA_HOME/cadence/cadence.sqlite3`, falling back to
`$HOME/.local/share/cadence/cadence.sqlite3`. The first run creates the six
default categories and no sample events. Without a usable data directory, Cadence
asks you to set one instead of opening a database in the working directory.
Only one Cadence session can use a timetable at a time, including while
running in the tray.

The first save each UTC day creates a JSON recovery copy in
`cadence.sqlite3.backups` beside the database. Cadence retains the seven
most recent daily copies. **… → Reveal data folder** locates them.
**Export backup** requires an unused filename. **Restore backup…** validates
the file and asks for confirmation. Cadence saves a separate copy of the
existing timetable before replacing it. JSON backups are limited to 64 MiB.

Removing the Debian package does not remove this data directory or a JSON
backup. Archive or delete either only when you explicitly intend to discard the
timetable.

If the database cannot be opened or migrated, Cadence keeps the original file
untouched and shows a recovery screen. Retry, reveal the data folder, or
explicitly confirm Archive and start fresh; the latter moves the database and
rollback journal into a timestamped `cadence-recovery-*` folder before creating
a new one.

## Validate

Run these checks before completing a milestone or submitting a change:

```sh
cargo fmt --all -- --check
cargo +stable clippy --workspace --locked --all-targets --all-features -- -D warnings \
  -W clippy::pedantic -W clippy::nursery -W rust-2018-idioms
cargo test --workspace --locked --all-targets --all-features

scripts/package-linux.sh
scripts/validate-linux-package.sh target/dist/cadence_<version>_amd64.deb
scripts/verify-linux-install.sh target/dist/cadence_<version>_amd64.deb
```

The strict lint command intentionally uses the installed stable toolchain so
new clippy diagnostics are caught early; CI separately verifies the pinned
Rust 1.100.1 toolchain.

## Manual verification

After running the application, verify the following on the supported baseline:

1. The window can be moved, resized, minimized, maximized/restored, and sent
   to the tray with its close control; **Show Cadence** restores it and
   **Quit Cadence** exits.
2. The category filter, weekday-header Day plan sheet, rolling date navigation,
   and appearance controls work; the selected date and filter remain visible
   after the sheet closes.
3. The fixed header and time gutter remain aligned while the grid scrolls.
   Horizontal Week scrolling advances the date range continuously, keeps seven
   day columns visible, and retains usable cards in narrow windows.
4. Adjacent events do not collide; conflicting legacy records are visibly
   flagged, and event hover/focus exposes their complete details.
5. The current-day tint and current-time line appear when today is displayed.
6. New event, empty-slot creation, event inspection, editing, duplication,
   deletion, multi-selection deletion, dragging, resizing, recurring scope
   edits, undo, and redo update the Week and open Day plan immediately.
7. Invalid titles, categories, and time ranges show field-level errors without
   changing stored data; cancelling a dirty form asks for confirmation.
8. Keyboard focus begins in the editor title, follows the form in order, and
   returns to the invoking card or slot when the dialog closes.
9. Restart the app and confirm events, categories, settings, and filter
   survive while Week opens with today in its leftmost column and a fresh
   scroll position.
10. Open Settings and confirm Themes and Typography are separate pages. Hover
    or focus themes and fonts to preview them across the app; click or press
    Enter/Space to commit, and leave or close Settings to restore the committed
    appearance.
11. Create a Daily or Weekly routine, cancel one occurrence, edit This and
    following, and verify the unaffected predecessor/exception history.
12. Export a JSON backup and verify its version, categories, preferences,
    events, recurring series, and exceptions; test recovery with a copy of an
    unreadable database.
13. Enable notifications, create a near-future reminder, and verify the
    operating system delivers it while Cadence is running. Click the reminder
    body or **View event** action and confirm Cadence opens the matching Day
    plan and event. Minimize the window and verify delivery continues; close
    the main window to the tray, then use **Show Cadence** to restore and
    **Quit Cadence** to exit.
14. Install the generated `.deb` on a clean Ubuntu 26.04 machine, upgrade from
    a prior package, remove Cadence, and confirm the local data directory is
    retained.
15. Verify the packaged desktop entry, icon, About dialog, and `cadence
    --version` output before publishing a draft release.
16. Jump to a leap day from Month, open a busy date and inspect the same event
    in Gantt at both scales. Check Agenda search and category totals with a
    filter applied, then return to Week.
17. Add an all-day event across a week boundary. Find it by an intermediate
    date in Agenda and check that the category duration stays the same.
18. Schedule a task by dragging it into Week. Undo, use **Schedule** to set
    a time, then add a milestone and link it to the task. Check the Gantt
    warning for a reversed order and compare a move against a saved baseline.
19. Apply a saved filter and open **Find free time**. Verify that hidden
    commitments block suggestions. Save a buffer and try an adjacent event
    to check the warning in the editor.
20. Export an iCalendar file and import it into a test timetable. Review
    overlapping candidates, switch the selection and undo the entire import.
    Reopen the original JSON backup in a test profile and check its planning
    records.
21. Give a task a priority, a deadline and two steps. Check one step,
    schedule the task, finish it and reopen it. Check that the time and
    progress survived each change.
22. Reuse a template on another date. Select two blocks, change their
    category and copy them to a new week. Try a conflicting destination
    and check that no partial copies appear.
23. Set Friday off and shorten Monday’s working hours. Mark a Monday
    all-day event free, then busy, and compare the suggested times.
24. Set a category budget below the scheduled time. Compare the overrun
    with the exported CSV, including a hidden category and a moved event.

On GNOME, a StatusNotifier/AppIndicator extension may be needed for the tray
icon to be shown by the desktop shell. The application remains usable and
notifications still follow the operating system permission when no tray host
is available.

## Project documents

- [Planning benchmark](docs/PLANNING.md) — calendar features and GPUI libraries.
- [Second benchmark](docs/PLANNING_2.md) — task tracking, scheduling and reports.
- [Roadmap](ROADMAP.md) — scope, milestones, and technical direction.
- [Product contract](PRODUCT.md) — product intent and experience principles.
- [Design record](DESIGN.md) — surface, geometry, and editor decisions.
- [Changelog](CHANGELOG.md) — release history and supported target.
- [User guide](docs/USER_GUIDE.md) — install, workflow, shortcuts, and data.
- [Release procedure](docs/RELEASING.md) — repeatable tag and package process.
