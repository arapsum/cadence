# Planning features for Cadence

This December 2026 comparison uses the products’ own documentation. It compares
workflows and feature coverage. The priorities reflect Cadence’s local-first,
single-user timetable and the cost of changing how it stores events.

The [second benchmark](PLANNING_2.md) covers twelve further workflows for tasks, scheduling and weekly reporting.

## Sixteen additions

All sixteen features are implemented in this development build. Each row links
to the workflow that inspired it. The [user guide](USER_GUIDE.md) covers the
controls and current limits.

| # | Feature | Benchmark | Cadence behavior |
| --- | --- | --- | --- |
| 1 | Month event calendar | [Google Calendar views](https://support.google.com/calendar/answer/6110849?co=GENIE.Platform%3DDesktop&hl=en) | Show complete weeks starting on the preferred weekday. Open a day, inspect an event or create one from a date cell. |
| 2 | Gantt chart | [Microsoft Project](https://support.microsoft.com/en-au/project/work-with-the-gantt-chart-view) | Compare timed events, date ranges and milestones at one-day or seven-day scale. |
| 3 | Jump to date | [Google Calendar shortcuts](https://support.google.com/calendar/answer/37034?hl=en) | Open a date picker from the period label or Ctrl+G in any workspace. |
| 4 | Event search | [Google Calendar search](https://support.google.com/calendar/answer/37176?hl=en) | Search visible dates by title, notes, category, date or time. Open a matching event or milestone. |
| 5 | All-day and multi-day events | [Apple Calendar](https://support.apple.com/en-euro/guide/calendar/icl1018/mac) | Give date-only events their own lane. Store an exclusive end date and show continued events across week boundaries. |
| 6 | Unscheduled task inbox | [Todoist calendar layout](https://www.todoist.com/help/todoist/features/use-the-calendar-layout-in-todoist-lPHRQTu0o) | Capture work with an optional duration and assign a date later. |
| 7 | Drag tasks onto the calendar | [Todoist time blocking](https://www.todoist.com/help/todoist/get-started/time-blocking-in-todoist-d6Pf1uTpc) | Preview an inbox item in Week or Day. Check conflicts before committing and support Undo. |
| 8 | Milestones | [Asana Timeline](https://help.asana.com/s/article/plan-and-execute-projects-with-timeline) | Mark a deadline with a diamond on the chart without reserving time. |
| 9 | Task dependencies | [Asana Gantt](https://help.asana.com/s/article/gantt-view) | Link tasks, reject dependency cycles and flag a successor scheduled before its predecessor finishes. |
| 10 | Planned versus current schedule | [Asana baselines](https://help.asana.com/s/article/gantt-view) | Save a named baseline and compare changed starts, finishes and durations. |
| 11 | Free-time finder | [Outlook Scheduling Assistant](https://support.microsoft.com/en-us/outlook/training/schedule-with-outlook-on-the-web) | Find gaps of a chosen length in local working hours. Include busy time from hidden categories. |
| 12 | Buffers between events | [Outlook event length settings](https://support.microsoft.com/en-us/outlook/make-all-your-events-shorter-automatically) | Preview how a break changes available times. Save a default and see warnings when editing events. |
| 13 | Saved filters across categories | [Todoist filters](https://www.todoist.com/help/todoist/features/introduction-to-filters-V98wIH) | Name and recall a combination of categories and search terms across views. |
| 14 | Time totals by category | [Google Calendar Time Insights](https://support.google.com/calendar/answer/10738043?hl=en-GB) | Sum the durations of matching occurrences by category as the Agenda query changes. |
| 15 | iCalendar import with conflict preview | [Google Calendar import](https://support.google.com/calendar/answer/37118?hl=en) | Review duplicates, unsupported entries and conflicts before choosing which events to import from a local `.ics` file. |
| 16 | iCalendar export | [Google Calendar export](https://support.google.com/calendar/answer/37111?hl=en) | Write `.ics` events with stable IDs and recurrence exceptions. Keep JSON backups for full recovery. |

## How the features work together

Month shows busy dates and Gantt compares durations. Recurring sessions get
separate bars, so a weekly meeting leaves the days between meetings free.
Agenda searches only the displayed dates, even for open-ended routines. A
multi-day event appears once in the results and matches any visible day it
covers. Only timed events contribute to the totals.

Tasks can stay in the inbox until they have a start time. Scheduling one
creates a linked event. Milestones have a date and take no time. Dependency
warnings and named baselines help the user decide which dates to change.
Cadence leaves those changes to the user.

The free-time finder checks the whole schedule within the displayed dates,
including hidden categories and all-day commitments. A saved buffer changes
the suggestions and adds a warning in the event editor. Users can still
schedule back-to-back events.

Planning records share the local SQLite transaction and JSON backup with
the timetable. Importing an iCalendar file merges the selected events in one
undoable change. Export covers calendar events and supported recurrence
rules. Use JSON to move the complete plan, including task links, baselines,
saved filters and preferences.

## GPUI component libraries

Cadence uses [GPUI Kit 1.1.0](https://github.com/longbridge/gpui-kit/releases/tag/v1.1.0).
Kit’s [gpui-pre feature](https://raw.githubusercontent.com/longbridge/gpui-kit/v1.1.0/crates/kit/Cargo.toml)
selects the official [GPUI 0.3.0 crate](https://crates.io/crates/gpui/0.3.0)
and its platform integration. The locked Linux build uses one GPUI runtime
with Wayland. The new controls use Kit and the chart uses GPUI drawing and
layout primitives.

| Additional library reviewed | Potential use | Fit with this build |
| --- | --- | --- |
| [gpuicn](https://github.com/karyalabs/gpuicn) | Editable component source for composite inputs and controls | Closest match. Its [0.16.0 workspace](https://raw.githubusercontent.com/karyalabs/gpuicn/main/Cargo.toml) uses Kit 1.1.0 and gpui_platform 0.3.0, and enables X11. Review individual components before adopting them. |
| [gpuikit 0.9.0](https://docs.rs/crate/gpuikit/0.9.0) | Alternative widget and theme toolkit | Depends on gpui-unofficial 1.14.x and its platform stack. Its types would require porting to the official runtime. |
| [gpui-ui-kit 0.5.10](https://docs.rs/crate/gpui-ui-kit/0.5.10) | Reusable inputs, buttons and other controls | Targets GPUI 0.2. Mixing versions would introduce incompatible window and entity types. |

None of the three additional libraries is a runtime dependency. See the
[user guide](USER_GUIDE.md) for the new controls and shortcuts.
