# Cadence user guide

Cadence is a local-first timetable. It helps you turn a day into clear time
blocks while keeping the week visible for context. Your timetable stays on the
machine where you create it.

## Install and launch

Download the `cadence_<version>_amd64.deb` asset from a GitHub release and
install it with:

```sh
sudo apt install ./cadence_<version>_amd64.deb
```

Launch **Cadence** from the application menu or run `cadence`. The supported
release environment is Ubuntu 26.04 LTS on x86_64 with a Wayland session.

## Choose a view and date

Cadence starts in **Week**. Use the buttons above the calendar to switch to
**Month** or **Gantt**. All three show the same timetable and keep your
category filter. Click the date label or press **Ctrl+G**, choose a date and
select **Go**. The arrows move by the current period. **Today** returns to
the current date and is available in the overflow menu on narrow windows.

### Month

Each cell shows the earliest events on that day. Click **+** to create an
event on that date, or click an event to inspect it. Click the date number
or **+N more** to see the entire Day plan. Use the arrow keys on a date to
move within the grid. Home and End go to the first and last day of that row.
Press Enter or Space to open the focused date. The month includes dimmed
dates from adjacent months to show complete weeks.

### Gantt

Choose **1 day** to compare durations by hour or **7 days** for the rolling
week. A row represents one scheduled occurrence. Its bar starts at the
event’s local time and spans its scheduled duration. The vertical red line
marks the current time when it falls inside the chart. Select a row to
inspect or edit the event. In the seven-day chart, select a day header to
open its Day plan. Use Day or Week to drag and resize events.

### Search and totals

Open **Agenda** or press **Ctrl+F**. Search covers the visible period and
active category filter, including the adjacent dates shown in Month.
Combine words from an event title, notes, category, date or displayed time.
For example, `design 2026-12-21` finds matching events on December 21.
The event count, scheduled duration and time per category update with the
results. Select a result or press Enter to inspect the first match.

## Plan your week

- **Week** is the main calendar, so you can compare seven days and spot the
  shape of the week at a glance. It opens with today in the leftmost column and
  shows the following six dates. Scroll horizontally to slide the seven-day
  viewport through adjacent dates; the range label follows the window instead
  of stopping at one fixed calendar week.
- Click a weekday header, or focus it and press Enter/Space, to open that
  date's focused **Day plan** in a sheet. The sheet keeps the full time grid,
  including event creation, editing, drag-and-resize, and scrolling.
- Close the Day plan with its close button, Escape, or a click outside the
  sheet. The selected date remains highlighted in Week.
- Use the date controls to shift the window by seven dates, or **Today** to
  return to a window whose leftmost date is today.
- When the Week surface has focus, press `h` or `l` to slide the seven-day
  window by one day. Press `j` or `k` to scroll the time grid by one hour.
- Use the category menu to focus on one type of work.
- Select an empty 30-minute time slot, or choose **New event**, to open the
  editor at the selected start time. Slot-created events begin with the
  existing one-hour duration and can be adjusted in the form.
- Choose **Select events** from the overflow menu, or hold Cmd/Ctrl while
  clicking an event card, to enter bulk-selection mode. Click event cards, or
  focus a card and press Enter/Space, to select them.
  Use **Select all**, **Delete selected**, or Escape to finish the operation.

An event can be moved by dragging its body and resized from its start or end.
Adjacent events are allowed, but overlapping events are rejected before they are
saved.

The sidebar shows what is happening now and what comes next.

## Recurring events

Choose Daily, Weekdays, or Weekly in the event editor. A new weekly routine
defaults to the weekday of its event date and shows that choice explicitly—for
example, “Weekly on Monday.” Change the date before customizing the weekday
buttons and the weekly day follows it automatically. Once you select custom
weekday buttons, those days are preserved while you adjust the date, so a
multi-day routine can be scheduled deliberately. Weekly routines also support
an inclusive end date. When editing or deleting a recurring event, choose
whether the change applies to one occurrence or this occurrence and all
following occurrences.

In bulk-selection mode, deleting recurring events cancels only the selected
occurrence dates. The rest of each recurring series remains scheduled, and the
complete batch can be restored with one Undo.

Choose a reminder in the editor, then enable desktop notifications in
**Settings**. Reminders are delivered while Cadence is running and remain
subject to the operating system's notification permission. Each reminder
identifies its category, date, and start time; click the notification body or
**View event** to restore Cadence and open the matching Day plan and event.
Closing the main window keeps Cadence running in the Linux tray, while
Minimize continues to minimize to the dock. Use **Show Cadence** to restore the
window or **Quit Cadence** to exit from the tray menu.

## Organize and recover

Create and edit categories in **Settings**. Category assignments are preserved
when you change themes, while their event surfaces, borders, indicators, and
filter dots adapt to the active palette. **Themes** and **Typography** are
separate settings pages. The Themes catalog uses three columns at normal
Settings widths and collapses for smaller windows. Hover or keyboard-focus a
theme or font to preview it across the application; click it or press
Enter/Space to commit. Leaving the option or closing Settings restores the last
committed appearance. The pages also provide light, dark, or system mode and
font-size controls.

Undo and redo apply to committed changes in the current session.
Choose **Export backup** in the toolbar menu and select a location for the
versioned JSON file. To replace the current timetable, choose **Restore
backup…** and review the backup details before confirming. Cadence saves a
copy of the current timetable in the data folder before restoring.

If a database cannot be opened, Cadence keeps the original file untouched
and offers recovery actions. Archive the old database only after confirming
that you want to start fresh.

## Keyboard shortcuts

| Action | Shortcut |
| --- | --- |
| Switch to Week, Month or Gantt | Cmd/Ctrl+1, Cmd/Ctrl+2, Cmd/Ctrl+3 |
| Choose a date | Cmd/Ctrl+G |
| Search the displayed dates in Agenda | Cmd/Ctrl+F |
| Move between dates in Month | Arrow keys, Home or End |
| Open a Day plan | Click a date or weekday header, or press Enter/Space when focused |
| Previous or next period | Alt+Left / Alt+Right |
| Slide the Week window by one day | `h` / `l` |
| Scroll the Week time grid by one hour | `j` / `k` |
| Go to today | Cmd/Ctrl+T |
| New event | Cmd/Ctrl+N |
| Start or toggle event selection | Cmd/Ctrl+Left Click |
| Select all visible events (selection mode) | Cmd/Ctrl+A |
| Delete selected events (selection mode) | Delete / Backspace |
| Close Day plan or cancel event selection | Escape |
| Undo | Cmd/Ctrl+Z |
| Redo | Cmd/Ctrl+Shift+Z or Ctrl+Y |

## Data location and limitations

Cadence stores its database at `$CADENCE_DATA_DIR/cadence.sqlite3` when that
variable is set. Otherwise it uses `$XDG_DATA_HOME/cadence/cadence.sqlite3`,
falling back to `$HOME/.local/share/cadence/cadence.sqlite3`.

Cadence does not currently include cloud synchronization, an in-app updater,
X11 support, or mobile/Windows/macOS builds. On GNOME, a StatusNotifier or
AppIndicator extension may be required to display the tray icon. Keep a recent
JSON backup before replacing or removing the package; package removal retains
the local data directory.
