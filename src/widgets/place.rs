//! Where widgets go. All of it is calculation.
use super::layout::{Kind, Place};
use eframe::egui::{Rect, Vec2, pos2, vec2};

/// The step of the grid that widgets are dragged on.
pub(super) const GRID: f32 = 16.;
/// Between a card and the one above it.
const GAP: f32 = 14.;
/// How close two widgets may come.
const NEAR: f32 = 8.;
/// Narrower displays have only the clock until somebody adds something.
const NARROW: f32 = 700.;

/// The free edge of a display.
pub fn inset(area: Rect) -> f32 {
    (area.width() * 0.03).clamp(23., 54.)
}

/// `rect`, moved as far as needed to be on the display.
pub fn inside(rect: Rect, area: Rect) -> Rect {
    let size = rect.size().min(area.size());
    let x = rect.left().min(area.right() - size.x).max(area.left());
    let y = rect.top().min(area.bottom() - size.y).max(area.top());
    Rect::from_min_size(pos2(x, y), size)
}

pub fn rect(place: Place, size: Vec2, area: Rect) -> Rect {
    inside(at(place, size, area), area)
}

/// Where the place is, also when that is outside the display.
fn at(place: Place, size: Vec2, area: Rect) -> Rect {
    let x = if place.right {
        area.right() - place.x - size.x
    } else {
        area.left() + place.x
    };
    let y = if place.bottom {
        area.bottom() - place.y - size.y
    } else {
        area.top() + place.y
    };
    Rect::from_min_size(pos2(x, y), size)
}

pub fn place_of(rect: Rect, area: Rect) -> Place {
    let right = rect.center().x > area.center().x;
    let bottom = rect.center().y > area.center().y;
    Place {
        right,
        bottom,
        x: if right {
            area.right() - rect.right()
        } else {
            rect.left() - area.left()
        },
        y: if bottom {
            area.bottom() - rect.bottom()
        } else {
            rect.top() - area.top()
        },
    }
}

/// The closest place on the grid, which lines up with the edges' free space.
pub fn snap(rect: Rect, area: Rect) -> Rect {
    let mut place = place_of(inside(rect, area), area);
    let edge = inset(area);
    let step = |at: f32| (edge + ((at - edge) / GRID).round() * GRID).max(0.);
    place.x = step(place.x);
    place.y = step(place.y);
    self::rect(place, rect.size(), area)
}

fn free(rect: Rect, others: &[Rect]) -> bool {
    let near = rect.expand(NEAR - 0.5);
    !others.iter().any(|other| near.intersects(*other))
}

/// `wanted`, or the closest place where it covers no other widget. Stays where
/// it was wanted on a full display.
pub fn settle(wanted: Rect, others: &[Rect], area: Rect) -> Rect {
    let wanted = inside(wanted, area);
    if free(wanted, others) {
        return wanted;
    }
    let edge = inset(area);
    let room = area.shrink(edge).size() - wanted.size();
    let count = |length: f32| (length.max(0.) / GRID) as u32 + 1;
    let start = pos2(area.right(), area.bottom()) - Vec2::splat(edge) - wanted.size();
    (0..count(room.x))
        .flat_map(|column| (0..count(room.y)).map(move |row| (column, row)))
        .map(|(column, row)| {
            let back = Vec2::new(column as f32, row as f32) * GRID;
            Rect::from_min_size(start - back, wanted.size())
        })
        .filter(|rect| free(*rect, others))
        .min_by(|a, b| {
            let far = |rect: &Rect| rect.center().distance_sq(wanted.center());
            far(a).total_cmp(&far(b))
        })
        .unwrap_or(wanted)
}

/// Which place every card gets on this display. What fits where it was put
/// stays there, the rest moves to the closest free place, and then those
/// without a place find one. `taken` is already in use. The saved places do not
/// change, so they count again when the display gets its old size back.
pub fn seat(cards: &[(Kind, Option<Place>, Vec2)], taken: &[Rect], area: Rect) -> Vec<Rect> {
    let mut used = taken.to_vec();
    let mut seats: Vec<Option<Rect>> = cards
        .iter()
        .map(|&(_, place, size)| {
            let rect = at(place?, size, area);
            let clear = !used.iter().any(|other| other.intersects(rect.shrink(0.5)));
            let fits = area.expand(0.5).contains_rect(rect) && clear;
            fits.then(|| {
                used.push(rect);
                rect
            })
        })
        .collect();
    for placed in [true, false] {
        for (&(kind, place, size), seat) in cards.iter().zip(&mut seats) {
            if seat.is_some() || place.is_some() != placed {
                continue;
            }
            let wanted = match place {
                Some(place) => rect(place, size, area),
                None => {
                    let edge = inset(area);
                    let corner = if kind == Kind::Clock {
                        area.right_top() + vec2(-size.x - edge, edge)
                    } else {
                        area.right_bottom() - size - Vec2::splat(edge)
                    };
                    Rect::from_min_size(corner, size)
                }
            };
            let found = settle(wanted, &used, area);
            used.push(found);
            *seat = Some(found);
        }
    }
    seats.into_iter().flatten().collect()
}

/// The places of a display that nobody has changed: the clock at the top right
/// and cards from the bottom up, as long as there is room.
pub fn usual(sizes: &[(Kind, Vec2)], area: Rect) -> Vec<(Kind, Rect)> {
    let edge = inset(area);
    let right = area.right() - edge;
    let mut top = area.top() + edge;
    let mut bottom = area.bottom() - edge;
    let mut placed = Vec::new();
    for &(kind, size) in sizes {
        if kind == Kind::Clock {
            let clock = Rect::from_min_size(pos2(right - size.x, top - 5.), size);
            top = clock.bottom() + 20.;
            placed.push((kind, clock));
            continue;
        }
        let card = Rect::from_min_size(pos2(right - size.x, bottom - size.y), size);
        if card.top() >= top && area.width() > NARROW {
            bottom = card.top() - GAP;
            placed.push((kind, card));
        }
    }
    placed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(width: f32, height: f32) -> Rect {
        Rect::from_min_size(pos2(0., 0.), vec2(width, height))
    }

    #[test]
    fn an_unchanged_display_looks_as_it_did() {
        let sizes = [
            (Kind::Clock, vec2(200., 100.)),
            (Kind::Storage, vec2(244., 91.)),
            (Kind::Load, vec2(244., 152.)),
            (Kind::Calendar, vec2(244., 214.)),
        ];
        let found = usual(&sizes, area(1440., 852.));
        let right = 1440. - 43.2;
        let storage = 852. - 43.2;
        assert_eq!(found[1].1.right_bottom(), pos2(right, storage));
        assert_eq!(found[2].1.bottom(), storage - 91. - 14.);
        assert_eq!(found[0].1.right_top(), pos2(right, 43.2 - 5.));
        // No room above the two others, and none at all when it is narrow.
        assert_eq!(usual(&sizes, area(1440., 600.)).len(), 3);
        assert_eq!(usual(&sizes, area(640., 852.)).len(), 1);
    }

    #[test]
    fn a_widget_moves_in_when_the_display_gets_smaller() {
        let large = area(1920., 1080.);
        let size = vec2(244., 152.);
        for at in [pos2(0., 0.), pos2(1600., 900.), pos2(900., 500.)] {
            let place = place_of(Rect::from_min_size(at, size), large);
            assert_eq!(rect(place, size, large).min, at);
            for small in [area(800., 600.), area(300., 200.), area(100., 100.)] {
                assert!(small.contains_rect(rect(place, size, small)), "{at:?}");
            }
        }
    }

    #[test]
    fn a_drop_lands_on_the_grid_and_beside_others() {
        let screen = area(1440., 852.);
        let size = vec2(244., 152.);
        let dropped = snap(Rect::from_min_size(pos2(1180., -40.), size), screen);
        assert!(screen.contains_rect(dropped));
        let edge = inset(screen);
        let off = (screen.right() - dropped.right() - edge) / GRID;
        assert!((off - off.round()).abs() < 0.001);
        let other = Rect::from_min_size(pos2(600., 300.), size);
        let found = settle(other.translate(vec2(10., 10.)), &[other], screen);
        assert!(screen.contains_rect(found) && !found.intersects(other));
        // Nothing is free, so it is where it was put.
        let small = area(260., 170.);
        let full = Rect::from_min_size(pos2(0., 0.), size);
        assert_eq!(settle(full, &[full], small), full);
    }

    fn put(x: f32, y: f32, size: Vec2, screen: Rect) -> (Kind, Option<Place>, Vec2) {
        let place = place_of(Rect::from_min_size(pos2(x, y), size), screen);
        (Kind::Notes, Some(place), size)
    }

    #[test]
    fn a_smaller_or_turned_display_moves_cards_apart_and_back() {
        let large = area(1920., 1080.);
        let size = vec2(244., 152.);
        let cards = [put(40., 40., size, large), put(700., 40., size, large)];
        let before = seat(&cards, &[], large);
        assert_eq!(before[1].min, pos2(700., 40.));
        for small in [area(600., 1000.), area(560., 500.)] {
            let found = seat(&cards, &[], small);
            assert!(found.iter().all(|rect| small.contains_rect(*rect)));
            assert!(!found[0].intersects(found[1]), "{found:?}");
        }
        assert_eq!(seat(&cards, &[], large), before);
    }

    #[test]
    fn a_card_without_room_or_a_place_is_still_on_the_display() {
        let screen = area(260., 170.);
        let size = vec2(244., 152.);
        let cards = [put(0., 0., size, screen), (Kind::Clock, None, size)];
        let found = seat(&cards, &[], screen);
        assert_eq!(found.len(), 2);
        assert!(found.iter().all(|rect| screen.contains_rect(*rect)));
        let large = area(1440., 852.);
        let used = seat(&cards[1..], &[], large);
        assert_eq!(used[0].right(), large.right() - inset(large));
        assert!(!seat(&cards[1..], &used, large)[0].intersects(used[0]));
    }
}
