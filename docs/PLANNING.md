# Planning features for Cadence

This December 2026 comparison uses the products’ own documentation. It compares
workflows and feature coverage. The priorities reflect Cadence’s local-first,
single-user timetable and the cost of changing how it stores events.

## Sixteen additions

Five features are implemented in this working tree. The other eleven are proposals.
Each row links to the behavior that inspired it and describes how it fits Cadence.

| # | Feature | Benchmark | Cadence behavior | Status |
| --- | --- | --- | --- | --- |
| 1 | Month event calendar | [Google Calendar views](https://support.google.com/calendar/answer/6110849?co=GENIE.Platform%3DDesktop&hl=en) | Show complete weeks starting on the preferred weekday. Open a day, inspect an event or create one from a date cell. | Implemented |
| 2 | Gantt chart | [Microsoft Project](https://support.microsoft.com/en-au/project/work-with-the-gantt-chart-view) | Pair each occurrence with its time-scaled bar. Switch between one day and seven days. | Implemented for scheduled events |
| 3 | Jump to date | [Google Calendar shortcuts](https://support.google.com/calendar/answer/37034?hl=en) | Open a date picker from the period label or Ctrl+G in any workspace. | Implemented |
| 4 | Event search | [Google Calendar search](https://support.google.com/calendar/answer/37176?hl=en) | Search Agenda by title, notes, category, date or time, then open the matching occurrence. | Implemented for visible dates |
| 5 | All-day and multi-day events | [Apple Calendar](https://support.apple.com/en-euro/guide/calendar/icl1018/mac) | Give date-only events their own lane. Store an exclusive end date and show continued events across week boundaries. | Proposed |
| 6 | Unscheduled task inbox | [Todoist calendar layout](https://www.todoist.com/help/todoist/features/use-the-calendar-layout-in-todoist-lPHRQTu0o) | Capture work with an optional duration and assign a date later. | Proposed |
| 7 | Drag tasks onto the calendar | [Todoist time blocking](https://www.todoist.com/help/todoist/get-started/time-blocking-in-todoist-d6Pf1uTpc) | Preview an inbox item in Week or Day. Check conflicts before committing and support Undo. | Proposed |
| 8 | Milestones | [Asana Timeline](https://help.asana.com/s/article/plan-and-execute-projects-with-timeline) | Mark a deadline with a diamond on the chart without reserving time. | Proposed |
| 9 | Task dependencies | [Asana Gantt](https://help.asana.com/s/article/gantt-view) | Link tasks, reject dependency cycles and flag a successor scheduled before its predecessor finishes. | Proposed |
| 10 | Planned versus current schedule | [Asana baselines](https://help.asana.com/s/article/gantt-view) | Save a named baseline and compare changed starts, finishes and durations. | Proposed |
| 11 | Free-time finder | [Outlook Scheduling Assistant](https://support.microsoft.com/en-us/outlook/training/schedule-with-outlook-on-the-web) | Find gaps of a chosen length in local working hours. Include busy time from hidden categories. | Proposed |
| 12 | Buffers between events | [Outlook event length settings](https://support.microsoft.com/en-us/outlook/make-all-your-events-shorter-automatically) | Offer a gap between adjacent commitments and preview its effect before changing a schedule. | Proposed |
| 13 | Saved filters across categories | [Todoist filters](https://www.todoist.com/help/todoist/features/introduction-to-filters-V98wIH) | Name and recall a combination of categories and search terms across views. | Proposed |
| 14 | Time totals by category | [Google Calendar Time Insights](https://support.google.com/calendar/answer/10738043?hl=en-GB) | Sum the durations of matching occurrences by category as the Agenda query changes. | Implemented |
| 15 | iCalendar import with conflict preview | [Google Calendar import](https://support.google.com/calendar/answer/37118?hl=en) | Read a local .ics file, preview duplicates, unsupported recurrence rules and overlaps, then let the user choose what to keep. | Proposed |
| 16 | iCalendar export | [Google Calendar export](https://support.google.com/calendar/answer/37111?hl=en) | Write portable .ics events with stable IDs and recurrence exceptions. Keep JSON backups for full recovery. | Proposed |

## Why this order

Month answers “which days are busy?” and Gantt answers “when does each block
start and finish?” Both use the same filtered occurrences as the timetable.
Recurring sessions have separate bars, so a weekly meeting leaves the days
between meetings free. Date navigation, search and totals work on the same
data without a new storage format.

For the next iteration, the free-time finder can reuse the existing conflict
rules. Longer project plans need a decision about date-only spans, milestones
and unscheduled work. Today each scheduled event starts and ends on one civil
day. Model those new types before adding dependency links, comparisons and
interchange. An unbounded recurring series also needs a bounded search horizon
before search can extend beyond the displayed dates.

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
