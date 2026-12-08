// Author: David M. Anderson
// Built with AI assistance (Claude, Anthropic)

use std::collections::HashMap;

use ratatui::layout::{Constraint, Layout, Position, Rect};

use crate::input::AltKey;

const MIN_WIDTH: u16 = 10;
const MIN_HEIGHT: u16 = 3;
const TRAY_ROWS: u16 = 5;
const SCALE: u64 = 1 << 16;
const HALF: u32 = 1 << 15;
pub const NUDGE_CELLS: i32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Split {
    SideBySide,
    Stacked,
}

impl Split {
    pub fn halves(self, area: Rect) -> [Rect; 3] {
        self.divide(area, HALF, (0, 0))
    }

    // Splits area at ratio (a share of SCALE given to the first half), keeping
    // each half at least its minimum when the area has room for both.
    fn divide(self, area: Rect, ratio: u32, mins: (u16, u16)) -> [Rect; 3] {
        let total = self.length(area);
        let available = total.saturating_sub(1);
        let mut first = cells_at(ratio, available);
        if available >= mins.0.saturating_add(mins.1) {
            first = first.clamp(mins.0, available - mins.1);
        }
        let divider = total.min(1);
        let second = total - first - divider;
        match self {
            Split::SideBySide => [
                Rect::new(area.x, area.y, first, area.height),
                Rect::new(area.x + first, area.y, divider, area.height),
                Rect::new(area.x + first + divider, area.y, second, area.height),
            ],
            Split::Stacked => [
                Rect::new(area.x, area.y, area.width, first),
                Rect::new(area.x, area.y + first, area.width, divider),
                Rect::new(area.x, area.y + first + divider, area.width, second),
            ],
        }
    }

    fn length(self, area: Rect) -> u16 {
        match self {
            Split::SideBySide => area.width,
            Split::Stacked => area.height,
        }
    }

    fn min_cells(self) -> u16 {
        match self {
            Split::SideBySide => MIN_WIDTH,
            Split::Stacked => MIN_HEIGHT,
        }
    }

    pub fn fits(self, area: Rect) -> bool {
        let [first, _, second] = self.halves(area);
        [first, second]
            .iter()
            .all(|half| half.width >= MIN_WIDTH && half.height >= MIN_HEIGHT)
    }

    fn peel(self, area: Rect, at_start: bool) -> (Rect, Rect) {
        let constraints = if at_start {
            [Constraint::Length(1), Constraint::Fill(1)]
        } else {
            [Constraint::Fill(1), Constraint::Length(1)]
        };
        let [a, b] = match self {
            Split::SideBySide => Layout::horizontal(constraints).areas(area),
            Split::Stacked => Layout::vertical(constraints).areas(area),
        };
        if at_start { (a, b) } else { (b, a) }
    }

    pub fn sliver_symbol(self) -> &'static str {
        match self {
            Split::SideBySide => "┆",
            Split::Stacked => "┄",
        }
    }

    pub fn divider_symbol(self) -> &'static str {
        match self {
            Split::SideBySide => "│",
            Split::Stacked => "─",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Node {
    Pane(usize),
    Split {
        split: Split,
        ratio: u32,
        first: Box<Node>,
        second: Box<Node>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Nudged {
    Missing,
    Pending,
    Moved,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sliver {
    pub panes: Vec<usize>,
    pub split: Split,
    pub area: Rect,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Areas {
    pub panes: Vec<(usize, Rect)>,
    pub dividers: Vec<(Split, Rect)>,
    pub slivers: Vec<Sliver>,
}

impl Areas {
    pub fn of(&self, id: usize) -> Option<Rect> {
        self.panes
            .iter()
            .find(|(pane, _)| *pane == id)
            .map(|(_, area)| *area)
    }

    pub fn at(&self, position: Position) -> Option<(usize, Rect)> {
        self.panes
            .iter()
            .copied()
            .find(|(_, area)| area.contains(position))
    }

    pub fn sliver_at(&self, position: Position) -> Option<&Sliver> {
        self.slivers
            .iter()
            .find(|sliver| sliver.area.contains(position))
    }

    pub fn sliver_holding(&self, id: usize) -> Option<&Sliver> {
        self.slivers
            .iter()
            .find(|sliver| sliver.panes.contains(&id))
    }
}

impl Node {
    pub fn areas(&self, area: Rect, hidden: &[usize]) -> Areas {
        let mut areas = Areas::default();
        self.collect(area, hidden, &mut areas);
        areas
    }

    fn collect(&self, area: Rect, hidden: &[usize], areas: &mut Areas) {
        let Node::Split {
            split,
            ratio,
            first,
            second,
        } = self
        else {
            if let Node::Pane(id) = self {
                areas.panes.push((*id, area));
            }
            return;
        };
        match (first.is_hidden(hidden), second.is_hidden(hidden)) {
            (false, false) => {
                let mins = (first.min_size(*split), second.min_size(*split));
                let [first_area, divider, second_area] = split.divide(area, *ratio, mins);
                first.collect(first_area, hidden, areas);
                areas.dividers.push((*split, divider));
                second.collect(second_area, hidden, areas);
            }
            (true, true) => areas.slivers.push(Sliver {
                panes: self.leaves(),
                split: *split,
                area,
            }),
            (first_hidden, _) => {
                let (folded, open) = if first_hidden {
                    (first, second)
                } else {
                    (second, first)
                };
                let (sliver, rest) = split.peel(area, first_hidden);
                areas.slivers.push(Sliver {
                    panes: folded.leaves(),
                    split: *split,
                    area: sliver,
                });
                open.collect(rest, hidden, areas);
            }
        }
    }

    pub fn leaves(&self) -> Vec<usize> {
        match self {
            Node::Pane(id) => vec![*id],
            Node::Split { first, second, .. } => {
                let mut leaves = first.leaves();
                leaves.extend(second.leaves());
                leaves
            }
        }
    }

    fn is_hidden(&self, hidden: &[usize]) -> bool {
        self.leaves().iter().all(|id| hidden.contains(id))
    }

    pub fn split(&mut self, target: usize, split: Split, new: usize) -> bool {
        match self {
            Node::Pane(id) if *id == target => {
                *self = Node::Split {
                    split,
                    ratio: HALF,
                    first: Box::new(Node::Pane(target)),
                    second: Box::new(Node::Pane(new)),
                };
                true
            }
            Node::Pane(_) => false,
            Node::Split { first, second, .. } => {
                first.split(target, split, new) || second.split(target, split, new)
            }
        }
    }

    // The fewest cells this subtree needs along split's direction.
    fn min_size(&self, split: Split) -> u16 {
        match self {
            Node::Pane(_) => split.min_cells(),
            Node::Split {
                split: own,
                first,
                second,
                ..
            } => {
                let (first, second) = (first.min_size(split), second.min_size(split));
                if *own == split {
                    first.saturating_add(1).saturating_add(second)
                } else {
                    first.max(second)
                }
            }
        }
    }

    // Moves the divider of the innermost visible split along split's direction
    // that holds target, by delta cells.
    pub fn nudge(
        &mut self,
        target: usize,
        split: Split,
        delta: i32,
        area: Rect,
        hidden: &[usize],
    ) -> Nudged {
        let Node::Split {
            split: own,
            ratio,
            first,
            second,
        } = self
        else {
            return match self {
                Node::Pane(id) if *id == target => Nudged::Pending,
                _ => Nudged::Missing,
            };
        };
        match (first.is_hidden(hidden), second.is_hidden(hidden)) {
            (true, true) => Nudged::Missing,
            (true, false) => second.nudge(target, split, delta, own.peel(area, true).1, hidden),
            (false, true) => first.nudge(target, split, delta, own.peel(area, false).1, hidden),
            (false, false) => {
                let mins = (first.min_size(*own), second.min_size(*own));
                let [first_area, _, second_area] = own.divide(area, *ratio, mins);
                let found = match first.nudge(target, split, delta, first_area, hidden) {
                    Nudged::Missing => second.nudge(target, split, delta, second_area, hidden),
                    found => found,
                };
                if found != Nudged::Pending || *own != split {
                    return found;
                }
                let available = own.length(area).saturating_sub(1);
                if available >= mins.0.saturating_add(mins.1) {
                    let current = i32::from(own.length(first_area));
                    let wanted =
                        (current + delta).clamp(i32::from(mins.0), i32::from(available - mins.1));
                    *ratio = ratio_for(u16::try_from(wanted).unwrap_or(0), available);
                }
                Nudged::Moved
            }
        }
    }

    pub fn without(self, target: usize) -> Option<Node> {
        match self {
            Node::Pane(id) if id == target => None,
            Node::Pane(_) => Some(self),
            Node::Split {
                split,
                ratio,
                first,
                second,
            } => match (first.without(target), second.without(target)) {
                (Some(first), Some(second)) => Some(Node::Split {
                    split,
                    ratio,
                    first: Box::new(first),
                    second: Box::new(second),
                }),
                (Some(only), None) | (None, Some(only)) => Some(only),
                (None, None) => None,
            },
        }
    }
}

fn cells_at(ratio: u32, available: u16) -> u16 {
    let cells = (u64::from(available) * u64::from(ratio) + SCALE / 2) / SCALE;
    u16::try_from(cells).unwrap_or(available).min(available)
}

fn ratio_for(cells: u16, available: u16) -> u32 {
    if available == 0 {
        return HALF;
    }
    let ratio = (u64::from(cells) * SCALE + u64::from(available) / 2) / u64::from(available);
    u32::try_from(ratio.min(SCALE)).unwrap_or(HALF)
}

// Moves the divider beside target that runs across key's direction, and says
// whether the layout had one to move.
pub fn nudge(
    layout: &mut Node,
    tray: Option<usize>,
    hidden: &[usize],
    area: Rect,
    target: usize,
    key: AltKey,
) -> bool {
    let Some((split, delta)) = key.divider_move() else {
        return false;
    };
    let main = main_area(tray, hidden, area);
    layout.nudge(target, split, delta, main, hidden) == Nudged::Moved
}

fn main_area(tray: Option<usize>, hidden: &[usize], area: Rect) -> Rect {
    match tray {
        Some(tray) if hidden.contains(&tray) => Split::Stacked.peel(area, false).1,
        Some(_) => tray_halves(area)[0],
        None => area,
    }
}

pub fn screen(layout: Option<&Node>, tray: Option<usize>, hidden: &[usize], area: Rect) -> Areas {
    let mut main = area;
    let mut tray_areas = Areas::default();
    if let Some(tray) = tray {
        if hidden.contains(&tray) {
            let (sliver, rest) = Split::Stacked.peel(area, false);
            main = rest;
            tray_areas.slivers.push(Sliver {
                panes: vec![tray],
                split: Split::Stacked,
                area: sliver,
            });
        } else {
            let [rest, divider, tray_area] = tray_halves(area);
            main = rest;
            tray_areas.dividers.push((Split::Stacked, divider));
            tray_areas.panes.push((tray, tray_area));
        }
    }
    let mut areas = layout
        .map(|layout| layout.areas(main, hidden))
        .unwrap_or_default();
    areas.panes.extend(tray_areas.panes);
    areas.dividers.extend(tray_areas.dividers);
    areas.slivers.extend(tray_areas.slivers);
    areas
}

pub fn tray_halves(area: Rect) -> [Rect; 3] {
    Layout::vertical([
        Constraint::Fill(1),
        Constraint::Length(1),
        Constraint::Length(TRAY_ROWS),
    ])
    .areas(area)
}

pub fn fits_tray(area: Rect) -> bool {
    area.height >= TRAY_ROWS + 1 + MIN_HEIGHT
}

pub fn junctions(dividers: &[(Split, Rect)]) -> Vec<(Position, &'static str)> {
    let lines: HashMap<Position, Split> = dividers
        .iter()
        .flat_map(|&(split, area)| area.positions().map(move |position| (position, split)))
        .collect();
    let crosses = |position: Option<Position>, split: Split| {
        position.is_some_and(|position| lines.get(&position) == Some(&split))
    };
    lines
        .iter()
        .filter_map(|(&at, &split)| {
            let (before, after) = match split {
                Split::SideBySide => (
                    at.x.checked_sub(1).map(|x| Position::new(x, at.y)),
                    Some(Position::new(at.x + 1, at.y)),
                ),
                Split::Stacked => (
                    at.y.checked_sub(1).map(|y| Position::new(at.x, y)),
                    Some(Position::new(at.x, at.y + 1)),
                ),
            };
            let perpendicular = match split {
                Split::SideBySide => Split::Stacked,
                Split::Stacked => Split::SideBySide,
            };
            let symbol = match (
                split,
                crosses(before, perpendicular),
                crosses(after, perpendicular),
            ) {
                (_, false, false) => return None,
                (_, true, true) => "┼",
                (Split::SideBySide, true, false) => "┤",
                (Split::SideBySide, false, true) => "├",
                (Split::Stacked, true, false) => "┴",
                (Split::Stacked, false, true) => "┬",
            };
            Some((at, symbol))
        })
        .collect()
}

pub fn neighbor(areas: &Areas, from: usize, key: AltKey, anchor: Position) -> Option<usize> {
    let origin = areas.of(from)?;
    let ahead = |area: Rect| -> Option<u16> {
        match key {
            AltKey::Left => origin.left().checked_sub(area.right()),
            AltKey::Right => area.left().checked_sub(origin.right()),
            AltKey::Up => origin.top().checked_sub(area.bottom()),
            AltKey::Down => area.top().checked_sub(origin.bottom()),
            _ => None,
        }
    };
    let across = |area: Rect| -> (u16, u16, u16) {
        match key {
            AltKey::Left | AltKey::Right => (area.top(), area.bottom(), anchor.y),
            _ => (area.left(), area.right(), anchor.x),
        }
    };
    let (origin_start, origin_end, _) = across(origin);
    let slivers = areas
        .slivers
        .iter()
        .map(|sliver| (sliver.panes[0], sliver.area));
    areas
        .panes
        .iter()
        .copied()
        .chain(slivers)
        .filter(|(id, _)| *id != from)
        .filter_map(|(id, area)| {
            let gap = ahead(area)?;
            let (start, end, anchor) = across(area);
            let overlap = end.min(origin_end).saturating_sub(start.max(origin_start));
            (overlap > 0).then_some((gap, !(start..end).contains(&anchor), u16::MAX - overlap, id))
        })
        .min()
        .map(|(_, _, _, id)| id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quad() -> Node {
        let mut layout = Node::Pane(0);
        layout.split(0, Split::SideBySide, 1);
        layout.split(0, Split::Stacked, 2);
        layout.split(1, Split::Stacked, 3);
        layout
    }

    #[test]
    fn splits_the_target_pane_only() {
        let layout = quad();
        let areas = layout.areas(Rect::new(0, 0, 81, 21), &[]);
        assert_eq!(areas.of(0), Some(Rect::new(0, 0, 40, 10)));
        assert_eq!(areas.of(2), Some(Rect::new(0, 11, 40, 10)));
        assert_eq!(areas.of(1), Some(Rect::new(41, 0, 40, 10)));
        assert_eq!(areas.of(3), Some(Rect::new(41, 11, 40, 10)));
        assert_eq!(areas.dividers.len(), 3);
    }

    #[test]
    fn removing_a_pane_gives_its_space_to_the_sibling() {
        let layout = quad().without(2).unwrap();
        let areas = layout.areas(Rect::new(0, 0, 81, 21), &[]);
        assert_eq!(areas.of(0), Some(Rect::new(0, 0, 40, 21)));
        assert_eq!(areas.of(2), None);
        assert_eq!(Node::Pane(5).without(5), None);
    }

    #[test]
    fn neighbor_moves_geometrically() {
        let areas = quad().areas(Rect::new(0, 0, 81, 21), &[]);
        let top_left = Position::new(0, 0);
        assert_eq!(neighbor(&areas, 0, AltKey::Right, top_left), Some(1));
        assert_eq!(neighbor(&areas, 0, AltKey::Down, top_left), Some(2));
        assert_eq!(neighbor(&areas, 0, AltKey::Left, top_left), None);
        assert_eq!(neighbor(&areas, 0, AltKey::Up, top_left), None);
        assert_eq!(
            neighbor(&areas, 3, AltKey::Left, Position::new(50, 15)),
            Some(2)
        );
    }

    #[test]
    fn neighbor_prefers_the_pane_level_with_the_cursor() {
        let mut layout = Node::Pane(0);
        layout.split(0, Split::SideBySide, 1);
        layout.split(1, Split::Stacked, 2);
        let areas = layout.areas(Rect::new(0, 0, 81, 21), &[]);
        assert_eq!(
            neighbor(&areas, 0, AltKey::Right, Position::new(5, 3)),
            Some(1)
        );
        assert_eq!(
            neighbor(&areas, 0, AltKey::Right, Position::new(5, 18)),
            Some(2)
        );
    }

    #[test]
    fn hidden_pane_folds_to_a_sliver_at_its_edge() {
        let mut layout = Node::Pane(0);
        layout.split(0, Split::SideBySide, 1);
        let areas = layout.areas(Rect::new(0, 0, 81, 21), &[1]);
        assert_eq!(areas.of(0), Some(Rect::new(0, 0, 80, 21)));
        assert_eq!(areas.of(1), None);
        assert!(areas.dividers.is_empty());
        let sliver = &areas.slivers[0];
        assert_eq!(
            (sliver.panes.clone(), sliver.area),
            (vec![1], Rect::new(80, 0, 1, 21))
        );

        let areas = layout.areas(Rect::new(0, 0, 81, 21), &[0]);
        assert_eq!(areas.of(1), Some(Rect::new(1, 0, 80, 21)));
        assert_eq!(areas.slivers[0].area, Rect::new(0, 0, 1, 21));
    }

    #[test]
    fn a_fully_hidden_split_folds_as_one_group() {
        let areas = quad().areas(Rect::new(0, 0, 81, 21), &[1, 3]);
        assert_eq!(areas.slivers.len(), 1);
        assert_eq!(areas.slivers[0].panes, vec![1, 3]);
        assert_eq!(areas.of(0), Some(Rect::new(0, 0, 80, 10)));
    }

    #[test]
    fn neighbor_reaches_a_sliver() {
        let mut layout = Node::Pane(0);
        layout.split(0, Split::SideBySide, 1);
        let areas = layout.areas(Rect::new(0, 0, 81, 21), &[1]);
        assert_eq!(
            neighbor(&areas, 0, AltKey::Right, Position::new(0, 0)),
            Some(1)
        );
        assert_eq!(neighbor(&areas, 0, AltKey::Left, Position::new(0, 0)), None);
    }

    fn junction_map(dividers: &[(Split, Rect)]) -> HashMap<(u16, u16), &'static str> {
        junctions(dividers)
            .into_iter()
            .map(|(position, symbol)| ((position.x, position.y), symbol))
            .collect()
    }

    #[test]
    fn junctions_where_dividers_meet() {
        let quad = junction_map(&quad().areas(Rect::new(0, 0, 81, 21), &[]).dividers);
        assert_eq!(quad, HashMap::from([((40, 10), "┼")]));

        let mut tee = Node::Pane(0);
        tee.split(0, Split::SideBySide, 1);
        tee.split(0, Split::Stacked, 2);
        let tee = junction_map(&tee.areas(Rect::new(0, 0, 81, 21), &[]).dividers);
        assert_eq!(tee, HashMap::from([((40, 10), "┤")]));
    }

    #[test]
    fn tray_runs_the_full_width_under_the_layout() {
        let mut layout = Node::Pane(0);
        layout.split(0, Split::SideBySide, 1);
        let areas = screen(Some(&layout), Some(7), &[], Rect::new(0, 0, 81, 30));
        assert_eq!(areas.of(7), Some(Rect::new(0, 25, 81, 5)));
        assert_eq!(areas.of(0), Some(Rect::new(0, 0, 40, 24)));
        let joins = junction_map(&areas.dividers);
        assert_eq!(joins, HashMap::from([((40, 24), "┴")]));

        let folded = screen(Some(&layout), Some(7), &[7], Rect::new(0, 0, 81, 30));
        assert_eq!(folded.of(0), Some(Rect::new(0, 0, 40, 29)));
        assert_eq!(folded.slivers[0].area, Rect::new(0, 29, 81, 1));
    }

    #[test]
    fn an_untouched_split_divides_as_it_always_has() {
        let constraints = [
            Constraint::Fill(1),
            Constraint::Length(1),
            Constraint::Fill(1),
        ];
        for length in 0..300 {
            let wide = Rect::new(3, 2, length, 7);
            assert_eq!(
                Split::SideBySide.halves(wide),
                Layout::horizontal(constraints).areas(wide),
                "width {length}"
            );
            let tall = Rect::new(3, 2, 7, length);
            assert_eq!(
                Split::Stacked.halves(tall),
                Layout::vertical(constraints).areas(tall),
                "height {length}"
            );
        }
    }

    #[test]
    fn a_ratio_comes_back_as_the_cells_it_was_made_from() {
        for available in 1..2000 {
            for cells in 0..=available {
                assert_eq!(cells_at(ratio_for(cells, available), available), cells);
            }
        }
    }

    fn side_by_side() -> Node {
        let mut layout = Node::Pane(0);
        layout.split(0, Split::SideBySide, 1);
        layout
    }

    #[test]
    fn nudging_moves_the_divider_beside_the_pane() {
        let area = Rect::new(0, 0, 81, 21);
        let mut layout = side_by_side();
        let nudge = |layout: &mut Node, target, delta| {
            layout.nudge(target, Split::SideBySide, delta, area, &[])
        };
        assert_eq!(nudge(&mut layout, 0, 2), Nudged::Moved);
        assert_eq!(layout.areas(area, &[]).of(0), Some(Rect::new(0, 0, 42, 21)));
        assert_eq!(nudge(&mut layout, 1, -4), Nudged::Moved);
        assert_eq!(layout.areas(area, &[]).of(0), Some(Rect::new(0, 0, 38, 21)));
        assert_eq!(
            layout.areas(area, &[]).of(1),
            Some(Rect::new(39, 0, 42, 21))
        );
        assert_eq!(
            layout.nudge(0, Split::Stacked, 2, area, &[]),
            Nudged::Pending
        );
    }

    #[test]
    fn a_moved_divider_keeps_its_proportion_as_the_window_resizes() {
        let mut layout = side_by_side();
        for _ in 0..10 {
            layout.nudge(0, Split::SideBySide, 2, Rect::new(0, 0, 81, 21), &[]);
        }
        assert_eq!(
            layout.areas(Rect::new(0, 0, 81, 21), &[]).of(0),
            Some(Rect::new(0, 0, 60, 21))
        );
        assert_eq!(
            layout.areas(Rect::new(0, 0, 161, 21), &[]).of(0),
            Some(Rect::new(0, 0, 120, 21))
        );
    }

    #[test]
    fn nudging_stops_at_the_smallest_usable_pane() {
        let area = Rect::new(0, 0, 81, 21);
        let mut layout = side_by_side();
        layout.split(1, Split::SideBySide, 2);
        for _ in 0..40 {
            layout.nudge(0, Split::SideBySide, 2, area, &[]);
        }
        let areas = layout.areas(area, &[]);
        assert_eq!(areas.of(1).map(|area| area.width), Some(MIN_WIDTH));
        assert_eq!(areas.of(2).map(|area| area.width), Some(MIN_WIDTH));
        assert_eq!(areas.of(0), Some(Rect::new(0, 0, 59, 21)));
    }

    #[test]
    fn nudging_picks_the_innermost_split_of_the_right_direction() {
        let area = Rect::new(0, 0, 81, 21);
        let mut layout = quad();
        assert_eq!(
            layout.nudge(3, Split::Stacked, -2, area, &[]),
            Nudged::Moved
        );
        let areas = layout.areas(area, &[]);
        assert_eq!(areas.of(1), Some(Rect::new(41, 0, 40, 8)));
        assert_eq!(areas.of(0), Some(Rect::new(0, 0, 40, 10)));
        assert_eq!(
            layout.nudge(3, Split::SideBySide, 2, area, &[]),
            Nudged::Moved
        );
        assert_eq!(
            layout.areas(area, &[]).of(3),
            Some(Rect::new(43, 9, 38, 12))
        );
    }

    #[test]
    fn a_folded_split_has_no_divider_to_move() {
        let area = Rect::new(0, 0, 81, 21);
        let mut layout = side_by_side();
        assert_eq!(
            layout.nudge(0, Split::SideBySide, 2, area, &[1]),
            Nudged::Pending
        );
        assert_eq!(layout.areas(area, &[]).of(0), Some(Rect::new(0, 0, 40, 21)));
        assert!(!nudge(
            &mut Node::Pane(0),
            None,
            &[],
            area,
            0,
            AltKey::ShiftRight
        ));
    }

    #[test]
    fn refuses_splits_that_leave_unusable_halves() {
        assert!(Split::SideBySide.fits(Rect::new(0, 0, 21, 3)));
        assert!(!Split::SideBySide.fits(Rect::new(0, 0, 20, 3)));
        assert!(!Split::Stacked.fits(Rect::new(0, 0, 80, 6)));
        assert!(Split::Stacked.fits(Rect::new(0, 0, 80, 7)));
    }
}
