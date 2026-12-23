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
The task inbox holds work until it is scheduled. Gantt shows milestones,
dependency warnings and changes from a saved baseline. Saved filters narrow
the visible plan. The free-time finder still checks hidden commitments and
can leave a break between events.

Cadence stores events, planning records, reminders and preferences locally.
Use iCalendar to exchange events and JSON to back up the full timetable.
The [planning benchmark](docs/PLANNING.md) describes all sixteen additions.
