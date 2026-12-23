# Cadence planning benchmark, second round

This December 2026 comparison starts with the [first sixteen features](PLANNING.md).
The question for this round is what happens after someone has filled out a
calendar. They need to decide what to do first, reuse a good plan, protect
time off and see where their time is going.

## What the benchmark showed

- [Todoist](https://www.todoist.com/help/todoist/features/introduction-to-deadlines-in-todoist-uMqbSLM6U)
  separates a commitment from the date chosen to work on it.
  [Microsoft To Do](https://support.microsoft.com/en-us/todo/add-steps-importance-notes-tags-and-categories-to-your-tasks)
  keeps progress on individual steps visible. Cadence currently knows when
  a task is scheduled but cannot tell whether it is finished.
- [Fantastical](https://flexibits.com/fantastical-ios/help/adding-events-and-tasks)
  reuses event details. [Apple Calendar](https://support.apple.com/en-euro/guide/calendar/icalwr13-events/mac)
  can copy a selection. Cadence has single-event duplication and bulk
  deletion, leaving repeated setup and group corrections to the user.
- [Google Calendar](https://support.google.com/calendar/answer/7638168?hl=en)
  lets working hours vary through the week. [Outlook](https://support.microsoft.com/en-us/outlook/calendar/change-an-appointment-meeting-or-event-in-outlook)
  separates an event’s visibility from its effect on availability. Cadence
  currently uses the same daily hours everywhere and blocks every all-day date.
- [Clockify](https://clockify.me/help/reports/weekly-report) breaks a week
  down by day, tracks estimates and exports data for analysis. Cadence has
  Agenda totals. The useful next step here is to compare **planned** time
  with a weekly allowance before committing more time.

## Twelve additions in implementation order

| # | Workflow | What the user should be able to do | Reference |
| --- | --- | --- | --- |
| 1 | Task completion | Finish and reopen work, review completed items and keep scheduled history. | [Todoist tasks](https://www.todoist.com/help/todoist/features/introduction-to-tasks-080OAXric) |
| 2 | Priorities | Assign one of four priorities and see urgent work first in the inbox. | [Todoist priorities](https://www.todoist.com/help/todoist/features/set-a-priority-in-todoist-Wy82Jp) |
| 3 | Task deadlines | Set a deadline independently of scheduling, spot overdue work and clear a date. | [Todoist deadlines](https://www.todoist.com/help/todoist/features/introduction-to-deadlines-in-todoist-uMqbSLM6U) |
| 4 | Task checklists | Break work into steps, check off individual steps and see progress. | [Microsoft To Do steps](https://support.microsoft.com/en-us/todo/add-steps-importance-notes-tags-and-categories-to-your-tasks) |
| 5 | Event templates | Save the details of a timed event and reuse them on another date. | [Fantastical templates](https://flexibits.com/blog/2021/01/getting-started-with-templates/) |
| 6 | Bulk category changes | Reclassify a selection of timed occurrences with one undoable action. | [Todoist multi-select](https://www.todoist.com/help/todoist/features/add-or-manage-multiple-tasks-in-todoist-PcPoskdUp) |
| 7 | Copy a schedule | Copy selected time blocks to a new starting date, preserving spacing and checking conflicts. | [Apple Calendar](https://support.apple.com/en-euro/guide/calendar/icalwr13-events/mac) |
| 8 | Weekly working hours | Give each weekday a schedule or mark it off, then use those hours when finding free time. | [Google Calendar](https://support.google.com/calendar/answer/7638168?hl=en) |
| 9 | Free or busy all-day events | Keep informational dates on the calendar without losing all the day’s suggestions. | [Outlook availability](https://support.microsoft.com/en-us/outlook/calendar/change-an-appointment-meeting-or-event-in-outlook) |
| 10 | Weekly time report | Compare scheduled hours by day and category and browse other weeks. | [Clockify weekly report](https://clockify.me/help/reports/weekly-report) |
| 11 | Category time budgets | Set weekly time limits per category and see remaining or excess time. | [Clockify estimates](https://clockify.me/help/projects/tracking-project-progress) |
| 12 | CSV report export | Save a week’s scheduled time in a spreadsheet-friendly local file. | [Clockify report export](https://clockify.me/help/reports/exporting-reports) |

## Fit with Cadence

Keep data local. Preserve old timetables and backups with defaults for new
fields. Treat task completion, deadline and scheduled time as separate facts.
Keep group changes atomic, and show when a selection would create a conflict.
Use the same local dates and occurrence exceptions as the calendar for reports.
