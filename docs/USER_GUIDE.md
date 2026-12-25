# Cadence user guide

Cadence is a local-first timetable. Your events, tasks and settings stay on
the machine where you create them. This guide covers Cadence 0.1.12.

## Install and launch

If you are upgrading, choose **Export backup** and quit
Cadence from the tray first. Upgrading from 0.1.11 keeps the same database
and backup formats. Keep the original backup if you might return to 0.1.10.

Download `cadence_0.1.12_amd64.deb` and `SHA256SUMS` from
[Cadence 0.1.12](https://github.com/arapsum/cadence/releases/tag/v0.1.12).
Open a terminal in the download folder to check the file and install it.

```sh
sha256sum -c SHA256SUMS && sudo apt install ./cadence_0.1.12_amd64.deb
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
week. Each timed occurrence gets its own bar, starting at the event’s
local time and spanning its scheduled duration. All-day bars cover whole
dates. Diamonds mark milestones. The vertical red line
marks the current time when it falls inside the chart. Select a row to
inspect or edit the event. In the seven-day chart, select a day header to
open its Day plan. Use Day or Week to drag and resize events.

To track a plan, set the dates and filters you want to capture. Select
**Save baseline**, enter a unique name and choose **Save**. After you
reschedule an event, compare its current bar with the muted mark beneath
it. Hover over a row for changes to the start, finish and duration.
**Compare baseline** lists saved plans. When one is selected, its name
replaces the button label. Choose **Comparison off** in that menu to hide it.

![Gantt baseline and dependency links for a magazine issue](screenshots/gantt-baseline.png)

In this example, **Layout review** moved from Tuesday to Wednesday. The gray
line shows the earlier dates. The diamond marks publication on Sunday.

### Search and totals

Open **Agenda** or press **Ctrl+F**. Search covers the visible period and
active category filter, including the adjacent dates shown in Month.
Combine words from an event title, notes, category, date or displayed time.
For example, `design 2026-12-21` finds matching events on December 21.
A multi-day event appears once and matches any visible date it covers.
The event count and time per category update with the results. Only timed
events add to the duration. Select a result or press Enter to open the
first match.

### Saved filters

Choose **Plan → Saved filters…**. Enter a unique name and select categories,
enter search words or do both. Any selected category can match. Leave the
category list empty to search all categories. The title and notes together
must contain every word. Choose **Save and apply**.

Choose a saved name to recall it. Use **Manage** to edit a filter or remove
it with the × button. **Clear** returns to the unfiltered plan and keeps the
definition. The active saved filter survives a restart. The toolbar category
and hidden categories still apply, so check both if an event is missing.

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
  **Select all** includes every visible timed event. Use **Edit** to
  change the selection’s category or copy its schedule. The **Delete**
  button shows how many events you will remove. Press Escape to cancel.

An event can be moved by dragging its body and resized from its start or end.
Adjacent events are allowed, but overlapping events are rejected before they are
saved.

The sidebar shows what is happening now and what comes next.

### Save a template

Inspect a timed event and choose **Save as template…**. Give it a unique
name and choose **Save template**. The name helps you find the template
without changing the event title.

Select a date and choose **Plan → Event templates… → Use**. Review the
title, times, category, notes and reminder in the editor before saving. Each
use starts as a single event. Even if you saved a recurring occurrence, its
series and task links stay with the original. **Remove** deletes a template
and leaves events you made with it in place.

![Saved templates ready to use on the selected Monday](screenshots/event-templates.png)

### Change or copy several events

Select timed events in Week or Day, then choose an action under **Edit**.

- **Change category…** assigns one category to the selection. Pick the
  category and choose **Apply category**. Only the selected dates of a
  recurring event change.
- **Copy schedule…** makes a new set of individual events. Set **New first
  date** to the date for the earliest block, then choose **Copy schedule**.
  For example, copying a Monday and Wednesday to start on Tuesday creates
  a Tuesday and Thursday. Times, categories, notes and reminders carry over.
  Recurrence rules and task links stay with the originals.

If a copy would overlap another event, the whole selection stays unchanged.
Choose a different date and try again. One Undo reverses a successful batch.

## Plan across dates

### All-day and multi-day events

Choose **Plan → New all-day event…**. Set **First day** and **Last day**
to the same date for one day. For a retreat from Monday through Wednesday,
choose Wednesday as the last day. Add a category and optional notes.

Under **Availability**, leave **Busy** selected to block suggestions on
those dates. Choose **Free** for information such as a birthday or exhibition
that should leave the day available. Select **Save**. Both choices allow
you to add timed events manually. All-day availability travels with an
iCalendar import or export.

Look above the time grid in Week or Day, or follow the bar across Month.
Click the bar to edit it or choose **Delete** and confirm.

### Task inbox

Choose **Plan → Task inbox** or **Tasks** on wider windows. Choose **New
task** and enter a title and category. A blank duration defaults to 60
minutes. Use **Details** to update an existing task.

- Set **Priority** from **P1 Urgent** to **P4 Normal** (the default).
  **Active** shows higher priorities first. Within a priority, tasks you
  can schedule come first.
- Set **Deadline** to the day the work is due. An unfinished task becomes
  overdue the next day. Moving its calendar block leaves its deadline
  unchanged. Use × beside the date to clear it.
- On **Checklist**, type a step and choose **Add step**. Tick completed
  steps or remove them with ×. Choose **Save** to update the progress count
  in the inbox. Finishing the last step leaves the task open until you
  check the task itself.

![Active tasks with priorities, deadlines and checklist progress above Week](screenshots/task-inbox.png)

Drag a task onto Week or Day. The preview snaps to the grid and shows
overlaps. You can also choose **Schedule** and enter a date and a 24-hour
start time such as `09:30`. The task must fit before midnight. Undo after
scheduling to return it to the inbox without a time. To edit a scheduled
block, choose **… → Open calendar event** on its row.

Check a task to finish it. **Completed** lists the most recently finished
items first. Uncheck one to reopen it. Completing a task preserves its
calendar block and dependency links. If filters hide a task, choose **… →
Show all tasks** in the inbox header. **Apply filters** restores filtering.

### Milestones and dependencies

Use **… → New milestone** in the inbox header to mark an important date
on Gantt and in Agenda without reserving time. A task’s own deadline can
be set separately in **Details**.

On a task or milestone, choose **… → Dependencies**. Select the tasks
that must finish first and choose **Save links**. Cadence rejects circular
links. Gantt connects visible items and flags tasks that start too early.
Links involving a milestone compare dates. You decide which dates to move.

### Free time and buffers

Choose **Plan → Find free time…** or press **Ctrl+Shift+F**. Pick the
event length and a buffer between events. Each result shows the earliest
start in a free interval and how long that interval lasts. Select
**New event** beside a result to fill in the date and times. You can adjust
them in the editor before saving.

The finder checks the displayed dates, the current time, recurring
exceptions and busy events in every category, including hidden ones.
Try a shorter length or a smaller buffer to see more options.

Choose **Working hours** to set your availability for each weekday.
**Calendar hours** uses the start and end from Settings. **Custom hours**
lets you set a different interval. **Day off** skips that weekday. Choose
**Save hours** to refresh the results. Your events stay in place.

**Save buffer as default** keeps your preferred break and enables a warning
when the event editor finds a shorter gap. You can still save adjacent
events. Saving a buffer leaves existing events in place. To disable warnings,
select **Off** and save the default again.

![Free-time finder with length and buffer options](screenshots/free-time.png)

## Review weekly time and budgets

Open **Plan → Weekly report…**. The report starts with the week containing
the selected date, using your preferred first weekday. The arrows and
**This week** change the report without moving the calendar. Select a day
in the chart for that day’s breakdown. Choose **Whole week** to return.

The report measures scheduled time. It includes timed events across all
categories, even when hidden or filtered. Moved occurrences count on their
new dates and cancellations drop out. Completed tasks still count if they
have calendar blocks. All-day events, milestones and unscheduled work add
no minutes.

![A week with 29 hours 30 minutes scheduled and Planning one hour over budget](screenshots/weekly-report.png)

From the week breakdown, choose **Set budgets…**. Enter whole hours such as
`4` or hours and minutes such as `4:30` for each category. The range is
`0:01` to `168:00`. Leave a field blank to clear that budget. Choose **Save
budgets**. Each budget repeats every week. You can continue scheduling
even when the report shows an overrun.

**Export CSV…** saves the full report week, even with a single day selected.
Choose an unused filename. Each category row includes seven daily values,
the total, the optional budget and the remaining time, all in minutes.
Negative remaining time means you exceeded the budget. The file omits
event titles and notes.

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
window or **Quit Cadence** to exit from the tray menu. If you minimize
while a dialog, sheet or file picker is open, use the desktop’s window
switcher to return to that window and keep the draft.

## Exchange events with other calendars

Open the **…** menu in the main toolbar.

- **Import iCalendar…** opens a local `.ics` file. Review the selected rows,
  duplicates, overlaps and unsupported entries. To choose between overlapping
  events in the file, clear the selected one first. Choose **Import selected**
  to add the checked events. One Undo removes the entire import.
- **Export iCalendar…** writes the timetable’s calendar events, including
  hidden categories, to a new file. Choose an unused filename. The export
  includes all-day events and supported recurring routines with exceptions.
  Recurring times use local wall-clock hours.

Import accepts files up to 4 MiB and 2,000 event components. Supported
routines include daily, weekdays and weekly schedules. Overnight timed
events, recurring all-day events, unsupported time zones and other recurrence
patterns may be flagged in the preview. Those rows stay out of the import.

Use **Export backup** for the full plan, including task details and completion,
milestones, links, baselines, templates, working hours, weekly budgets,
saved filters, buffers and preferences.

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

Undo and redo apply to committed changes in the current session. Undoing a
schedule change keeps later changes to appearance, notifications, reduced
motion and the category filter when that category is still available.

### Automatic and manual backups

The first time you save changes each day (UTC), Cadence creates a JSON copy
of your saved timetable. Choose **… → Reveal data folder** and open
`cadence.sqlite3.backups`. Each file is named `cadence-auto-YYYY-MM-DD.json`.
Cadence keeps the seven most recent daily copies, even across restarts.
A day without changes does not use a slot. If an automatic backup fails,
the timetable is still saved. Cadence retries on the next save.

For a copy of your latest changes, choose **… → Export backup** and give the
JSON file a new name outside the automatic backup folder. Existing files are
never replaced. Keep a copy on another device in case this disk fails.

To use either kind of backup, choose **… → Restore backup…** and review
the details before confirming. Cadence first saves the current timetable as
`cadence-before-restore-…json` in the data folder. These safety copies are
separate from the seven daily copies. Export and restore both have a 64 MiB
limit. If the safety copy cannot be saved, the restore stops without
replacing your timetable.

### Opening problems

If the timetable is already in use, return to the original session using
**Show Cadence** in the tray. To switch sessions, choose **Quit Cadence** in
the original one and **Retry** in the new one. Closing a window does not
release the timetable. If Cadence cannot locate a data folder, set
`CADENCE_DATA_DIR` to the folder containing your database and restart.

If a database cannot be opened, Cadence keeps the original file untouched
and offers recovery actions. Archive the old database only after confirming
that you want to start fresh.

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
