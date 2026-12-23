<!-- product-spec-version: 1 -->

# Cadence

## Platform

adaptive

## Users

Cadence is for people who plan their own days and want a calm, local-first
overview of how their week is structured.

## Primary job

Answer “what should I be doing now?” and “how is my week structured?” quickly
with a timetable that stays readable as events overlap.

## Product shape

Cadence is a native desktop app built in Rust with GPUI. Week, Month,
Gantt and the focused Day plan share one local event model with categories,
colors, notes and local wall-clock times.

## Experience principles

- Keep the time grid spatially honest: event position and duration are the
  source of truth.
- Keep overlaps readable and individually targetable.
- Prefer a quiet, information-dense canvas to dashboard decoration.
- Make navigation, filtering, scrolling, and theme changes reversible and
  obvious.
- Treat empty, invalid, and repository failures as intentional UI states.

## Current scope

Cadence opens in Week. Use Week or the focused Day plan to create, move,
resize or edit scheduled events. Use Month to find a busy date and Gantt
to compare durations across one or seven days. Agenda searches the displayed
dates and shows scheduled time per category. All views respect the active
category filter.

Timed events fit within a single civil day. All-day events can span dates.
The inbox tracks priorities, deadlines, steps and completion independently
of scheduling. Gantt shows milestones, dependency warnings and changes from
a saved baseline. Templates and schedule copies make it easy to repeat a plan.

Saved filters narrow the visible plan. The free-time finder checks hidden
commitments, working hours and the busy status of all-day events. It can
leave a break between events. The weekly report compares scheduled hours
across all categories with personal budgets and exports totals to CSV.

Cadence stores events, planning records, reminders and preferences locally.
Use iCalendar to exchange events and JSON to back up the full timetable.
The [first benchmark](docs/PLANNING.md) covers the sixteen calendar and
planning additions. The [second benchmark](docs/PLANNING_2.md) covers the
twelve additions for task tracking, scheduling and reporting.
