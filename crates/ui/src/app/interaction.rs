use gpui_kit::{Bounds, Pixels, Point, px};

use crate::{
    calendar::{CalendarViewMode, ResizeEdge, propose_move, propose_resize},
    domain::{DateRange, EventDraft, EventOccurrence, OccurrenceId, ScheduleConflict},
};

use super::style::PIXELS_PER_MINUTE;

const AUTO_SCROLL_EDGE: f32 = 32.0;
const AUTO_SCROLL_MAX_STEP: f32 = 16.0;

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub(super) enum ManipulationKind {
    Move,
    Resize(ResizeEdge),
}

#[derive(Debug, Clone)]
pub(super) struct DragPayload {
    pub(super) occurrence_id: OccurrenceId,
    pub(super) surface: CalendarViewMode,
    pub(super) kind: ManipulationKind,
    pub(super) original_day: u8,
}

#[derive(Debug, Clone)]
pub(super) struct Manipulation {
    pub(super) event: EventOccurrence,
    pub(super) kind: ManipulationKind,
    pub(super) surface: CalendarViewMode,
    pub(super) proposed: EventDraft,
    pub(super) conflict: Option<ScheduleConflict>,
    original_day: u8,
    last_update: Option<ManipulationUpdate>,
    grab_offset_minutes: i32,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct ManipulationUpdate {
    pub(super) pointer: Point<Pixels>,
    pub(super) viewport: Bounds<Pixels>,
    pub(super) scroll_offset: Point<Pixels>,
    pub(super) plane_width: f32,
    pub(super) column_width: f32,
    pub(super) column_count: usize,
    pub(super) range: DateRange,
    pub(super) snap_minutes: u16,
}

impl Manipulation {
    #[allow(clippy::cast_possible_truncation)]
    pub(super) fn new(
        payload: &DragPayload,
        event: &EventOccurrence,
        cursor_offset: Point<Pixels>,
    ) -> Self {
        let grab_offset_minutes = match payload.kind {
            ManipulationKind::Move => (cursor_offset.y.as_f32() / PIXELS_PER_MINUTE).round() as i32,
            ManipulationKind::Resize(_) => 0,
        };
        Self {
            event: event.clone(),
            kind: payload.kind,
            surface: payload.surface,
            proposed: event.draft(),
            conflict: None,
            original_day: payload.original_day,
            last_update: None,
            grab_offset_minutes,
        }
    }

    #[allow(clippy::cast_possible_truncation)]
    pub(super) fn update(&mut self, update: ManipulationUpdate) {
        self.last_update = Some(update);

        let local_x = update.pointer.x.as_f32()
            - update.viewport.origin.x.as_f32()
            - update.scroll_offset.x.as_f32();
        let local_y = update.pointer.y.as_f32()
            - update.viewport.origin.y.as_f32()
            - update.scroll_offset.y.as_f32();
        let day = if update.column_width > 0.0 {
            let maximum_day =
                i32::try_from(update.column_count.saturating_sub(1)).unwrap_or(i32::MAX);
            (local_x / update.column_width).floor().clamp(
                0.0,
                f32::from(u16::try_from(maximum_day).unwrap_or(u16::MAX)),
            ) as i32
        } else {
            0
        };
        let pointer_minute = (local_y / PIXELS_PER_MINUTE).round() as i32;
        self.proposed = match self.kind {
            ManipulationKind::Move => {
                let original_start = i32::from(crate::domain::minutes_since_midnight(
                    self.event.start_time(),
                ));
                let minute_delta = pointer_minute - self.grab_offset_minutes - original_start;
                propose_move(
                    &self.event.draft(),
                    day - i32::from(self.original_day),
                    minute_delta,
                    update.snap_minutes,
                )
                .unwrap_or_else(|| self.event.draft())
            }
            ManipulationKind::Resize(edge) => propose_resize(
                &self.event.draft(),
                edge,
                pointer_minute,
                update.snap_minutes,
            ),
        };
    }

    pub(super) fn target_day(&self) -> usize {
        self.last_update
            .and_then(|update| super::presentation::day_index(update.range, self.proposed.date))
            .unwrap_or_else(|| usize::from(self.original_day))
    }

    pub(super) fn changed(&self) -> bool {
        self.proposed != self.event.draft()
    }

    pub(super) fn auto_scroll(&mut self) -> Option<Point<Pixels>> {
        // A timer tick can precede the surface's first drag-move event.
        let mut update = self.last_update?;
        let offset = update.next_scroll_offset();
        if offset == update.scroll_offset {
            return None;
        }
        update.scroll_offset = offset;
        self.update(update);
        Some(offset)
    }

    pub(super) const fn occurrence_id(&self) -> OccurrenceId {
        self.event.id()
    }

    pub(super) const fn surface(&self) -> CalendarViewMode {
        self.surface
    }

    pub(super) fn set_conflict(&mut self, conflict: Option<ScheduleConflict>) {
        self.conflict = conflict;
    }
}

impl ManipulationUpdate {
    fn next_scroll_offset(&self) -> Point<Pixels> {
        let x = edge_velocity(
            self.pointer.x.as_f32(),
            self.viewport.origin.x.as_f32(),
            self.viewport.right().as_f32(),
        );
        let y = edge_velocity(
            self.pointer.y.as_f32(),
            self.viewport.origin.y.as_f32(),
            self.viewport.bottom().as_f32(),
        );
        let x = if self.column_count > 1 { x } else { 0.0 };
        if x == 0.0 && y == 0.0 {
            return self.scroll_offset;
        }
        let max_x = (self.viewport.size.width.as_f32() - self.plane_width).min(0.0);
        let max_y = (self.viewport.size.height.as_f32() - super::style::PLANE_HEIGHT).min(0.0);
        // ScrollHandle stores the translation of the content, not the viewport.
        px_point(
            (self.scroll_offset.x.as_f32() - x).clamp(max_x, 0.0),
            (self.scroll_offset.y.as_f32() - y).clamp(max_y, 0.0),
        )
    }
}

fn edge_velocity(position: f32, start: f32, end: f32) -> f32 {
    if position < start + AUTO_SCROLL_EDGE {
        -((start + AUTO_SCROLL_EDGE - position) / AUTO_SCROLL_EDGE).clamp(0.0, 1.0)
            * AUTO_SCROLL_MAX_STEP
    } else if position > end - AUTO_SCROLL_EDGE {
        ((position - (end - AUTO_SCROLL_EDGE)) / AUTO_SCROLL_EDGE).clamp(0.0, 1.0)
            * AUTO_SCROLL_MAX_STEP
    } else {
        0.0
    }
}

const fn px_point(x: f32, y: f32) -> Point<Pixels> {
    Point::new(px(x), px(y))
}

#[cfg(test)]
mod tests {
    use gpui_kit::{Bounds, px, size};
    use jiff::civil::date;

    use super::{DateRange, ManipulationUpdate, px_point};

    #[test]
    fn dragging_at_an_edge_reveals_content_in_the_pointer_direction() {
        let mut update = ManipulationUpdate {
            pointer: px_point(799.0, 599.0),
            viewport: Bounds::new(px_point(100.0, 100.0), size(px(700.0), px(500.0))),
            scroll_offset: px_point(-700.0, -600.0),
            plane_width: 2100.0,
            column_width: 100.0,
            column_count: 21,
            range: DateRange::new(date(2026, 12, 1), date(2026, 12, 22)).unwrap(),
            snap_minutes: 15,
        };
        let later = update.next_scroll_offset();
        assert!(later.x < update.scroll_offset.x && later.y < update.scroll_offset.y);

        update.pointer = px_point(101.0, 101.0);
        let earlier = update.next_scroll_offset();
        assert!(earlier.x > update.scroll_offset.x && earlier.y > update.scroll_offset.y);
        update.scroll_offset = px_point(0.0, 0.0);
        assert_eq!(update.next_scroll_offset(), update.scroll_offset);
    }
}
