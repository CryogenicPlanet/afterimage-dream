use dream_layers::{Book, Room};
use dream_scenery::{Detail, build};
use std::collections::VecDeque;

/// Flood from the real entrance with a body-sized footprint. This is a
/// conservative content check independent of the runtime route planner.
fn check(room: &Room) {
    const R: f32 = 0.30;
    const METRE: i32 = 10;
    let mut boxes = Vec::new();
    for p in &room.props {
        let a = build(&p.kind, p.seed, 1., Detail::Far)
            .unwrap_or_else(|| panic!("missing fixture {}", p.kind));
        if p.decorative {
            continue;
        }
        boxes.extend(
            a.placed_boxes(p.at, p.yaw.to_radians(), [1.; 3])
                .filter(|b| b[1] - b[4] * 0.5 < 1.83 && b[1] + b[4] * 0.5 > 0.10),
        );
    }
    let walk = |[x, z]: [f32; 2]| {
        room.contains([x - R, z - R])
            && room.contains([x + R, z + R])
            && !boxes
                .iter()
                .any(|b| (x - b[0]).abs() < R + b[3] * 0.5 && (z - b[2]).abs() < R + b[5] * 0.5)
    };
    let [x, z, y, x2] = room.bounds;
    let width = ((y - x) * METRE as f32).ceil() as i32;
    let depth = ((x2 - z) * METRE as f32).ceil() as i32;
    let mut visited = vec![false; (width * depth) as usize];
    let mut reachable = vec![];
    let [px, pz, _] = room.entry;
    assert!(walk([px, pz]));
    let cell = |[a, b]: [f32; 2]| {
        ((a - x) * METRE as f32).round() as i32 + width * ((b - z) * METRE as f32).round() as i32
    };
    let mut q = VecDeque::from([cell([px, pz])]);
    while let Some(i) = q.pop_front() {
        if !(0..width * depth).contains(&i) || visited[i as usize] {
            continue;
        }
        visited[i as usize] = true;
        let at = [
            x + (i % width) as f32 / METRE as f32,
            z + (i / width) as f32 / METRE as f32,
        ];
        if !walk(at) {
            continue;
        }
        reachable.push(at);
        q.extend([i + 1, i - 1, i + width, i - width]);
    }
    let check_position = |label: &str, at: [f32; 2], distance: f32| {
        let near = reachable
            .iter()
            .map(|p| (p[0] - at[0]).hypot(p[1] - at[1]))
            .fold(f32::MAX, f32::min);
        assert!(
            near <= distance,
            "In {}, {label} is {near:.2}m from walkable ground (limit {distance})",
            room.title
        );
    };
    for (id, place) in &room.places {
        if !place.label.is_empty() {
            check_position(id, place.at, 1.25);
        }
    }
    for name in ["subject", "keeper", "shutter"] {
        if let Some(p) = room.places.get(name) {
            check_position(name, p.at, 0.10);
        }
    }
    for person in &room.cast {
        for id in &person.stops {
            check_position(
                &format!("{} visiting {id}", person.who),
                room.places[id].at,
                0.10,
            );
        }
    }
}

#[test]
fn reachable_with_body_and_fittings() {
    let book = Book::standard();
    check(&book.platform);
    check(&book.archive);
}
