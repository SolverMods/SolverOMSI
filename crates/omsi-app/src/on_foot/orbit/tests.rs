//! Tests of the camera round the walker: the geometry it keeps clear by, the zoom, the turn.

use super::*;

const DT: f64 = 1.0 / 60.0;

fn wall(x: f64, y: f64, half: (f64, f64), heading_deg: f64, z: (f64, f64)) -> Obb {
    Obb {
        center: DVec2::new(x, y),
        half: DVec2::new(half.0, half.1),
        heading: heading_deg.to_radians(),
        z0: z.0,
        z1: z.1,
        velocity: DVec2::ZERO,
        mass: 0.0,
        pole: None,
        id: -1,
    }
}

const HEAD: DVec3 = DVec3::new(0.0, 0.0, 1.5);
const NORTH: DVec3 = DVec3::Y;

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

fn standing(yaw: f32, pitch: f32) -> Walker {
    Walker { head: HEAD, stand: Stand::Ground, height: 0.0, vz: 0.0, yaw, pitch, settling: false }
}

fn open(_: DVec3, _: DVec3, len: f64) -> f64 {
    len
}

/// (A test's surroundings: how far it is clear any way, walls and all.)
impl<F: Fn(DVec3, DVec3, f64) -> f64> Around for F {
    fn clear(&self, from: DVec3, dir: DVec3, len: f64) -> f64 {
        self(from, dir, len)
    }

    fn beside(&self, from: DVec3, dir: DVec3, len: f64) -> Option<f64> {
        Some(self(from, dir, len))
    }
}

/// No scenery but the boxes.
fn no_solids(_: DVec3, _: DVec3, len: f64, _: f64) -> f64 {
    len
}

#[test]
fn a_ray_meets_a_turned_box_where_its_side_is() {
    // half 1 across and 3 along, 10 m north: end on, side on, and corner on
    let hit = |deg: f64, half| ray_to_box(HEAD, NORTH, 20.0, &wall(0.0, 10.0, half, deg, (0.0, 3.0)), 0.0).unwrap();
    assert!(near(hit(0.0, (1.0, 3.0)), 7.0));
    assert!(near(hit(90.0, (1.0, 3.0)), 9.0));
    assert!(near(hit(45.0, (1.0, 1.0)), 10.0 - 2f64.sqrt()));
    // the camera stops its skin before it
    let o = wall(0.0, 10.0, (1.0, 3.0), 90.0, (0.0, 3.0));
    assert!(near(ray_to_box(HEAD, NORTH, 20.0, &o, 0.2).unwrap(), 8.8));
    // further than the ray goes, behind it, beside it
    assert_eq!(ray_to_box(HEAD, NORTH, 8.0, &o, 0.2), None);
    assert_eq!(ray_to_box(HEAD, -NORTH, 20.0, &o, 0.2), None);
    assert_eq!(ray_to_box(HEAD + DVec3::X * 4.0, NORTH, 20.0, &o, 0.2), None);
}

#[test]
fn a_box_over_or_under_the_ray_is_not_in_its_way() {
    let sign = wall(0.0, 5.0, (1.0, 1.0), 0.0, (2.5, 3.0));
    assert_eq!(ray_to_box(HEAD, NORTH, 20.0, &sign, 0.2), None, "under it");
    let up = looking(0.0, 15.0);
    assert!(ray_to_box(HEAD, up, 20.0, &sign, 0.2).is_some(), "up into it");
    let kerb = wall(0.0, 5.0, (1.0, 1.0), 0.0, (0.0, 0.4));
    assert_eq!(ray_to_box(HEAD, NORTH, 20.0, &kerb, 0.2), None, "over it");
    // a roof straight overhead
    let roof = wall(0.0, 0.0, (4.0, 4.0), 30.0, (3.0, 3.2));
    assert!(near(ray_to_box(HEAD, DVec3::Z, 20.0, &roof, 0.2).unwrap(), 1.3));
}

#[test]
fn a_box_one_stands_in_does_not_hold_the_camera() {
    let hall = wall(0.0, 0.0, (20.0, 30.0), 20.0, (0.0, 9.0));
    assert_eq!(ray_to_box(HEAD, NORTH, 100.0, &hall, 0.2), None);
    // leaning on a wall, nearer than the skin: shut that way only
    let close = wall(0.0, 1.1, (3.0, 1.0), 0.0, (0.0, 3.0));
    assert_eq!(ray_to_box(HEAD, NORTH, 5.0, &close, 0.2), Some(0.0));
    assert_eq!(ray_to_box(HEAD, -NORTH, 5.0, &close, 0.2), None);
    assert_eq!(ray_to_box(HEAD, DVec3::X, 5.0, &close, 0.2), None);
}

#[test]
fn the_way_out_of_a_body_goes_on_into_the_next_part() {
    let front = wall(0.0, 0.0, (1.25, 5.0), 90.0, (0.0, 3.0));
    assert!(near(ray_out_of_box(HEAD, DVec3::X, &front), 5.0));
    assert!(near(ray_out_of_box(HEAD, NORTH, &front), 1.25));
    assert!(near(ray_out_of_box(HEAD, DVec3::Z, &front), 1.5));
    let rear = wall(-8.0, 0.0, (1.25, 4.0), 90.0, (0.0, 3.0));
    let train = [front, rear];
    assert!(near(ray_within(HEAD, -DVec3::X, 30.0, &train), 12.0));
    assert!(near(ray_within(HEAD, -DVec3::X, 3.0, &train), 3.0));
    // the other part is no way out to the side, nor from beyond a gap
    assert!(near(ray_within(HEAD, NORTH, 30.0, &train), 1.25));
    let far = wall(-12.0, 0.0, (1.25, 4.0), 90.0, (0.0, 3.0));
    assert!(near(ray_within(HEAD, -DVec3::X, 30.0, &[front, far]), 5.0));
}

#[test]
fn the_camera_stays_over_the_ground() {
    let flat = |_: f64, _: f64, _: f64| Some(0.0);
    // from below: down to OVER_GROUND and no further, exactly
    let down = -looking(0.0, 45.0);
    let t = ray_over_ground(HEAD, down, 12.0, flat);
    assert!((t - (1.5 - OVER_GROUND) * 2f64.sqrt()).abs() < 1e-6, "{t}");
    assert!(near(ray_over_ground(HEAD, NORTH, 12.0, flat), 12.0));
    // up a bank behind the walker, 45 degrees from 3 m on
    let bank = |_: f64, y: f64, _: f64| Some((y - 3.0).max(0.0));
    let t = ray_over_ground(HEAD, NORTH, 12.0, bank);
    assert!((t - 4.25).abs() < 0.05, "{t}");
    // nothing known, or the ground over the walker already: no say
    assert!(near(ray_over_ground(HEAD, down, 12.0, |_, _, _| None), 12.0));
    assert!(near(ray_over_ground(HEAD, down, 12.0, |_, _, _| Some(5.0)), 12.0));
}

/// In a bus, whichever way one looks: in its body, over its floor and under its ceiling.
#[test]
fn in_a_bus_the_camera_stays_in_its_body() {
    let body = wall(0.0, 0.0, (1.25, 6.0), 37.0, (-0.6, 2.6));
    let around = Surroundings { walls: Vec::new(), solids: &no_solids, rooms: vec![body], aboard: true, feet: 0.0, floor: &|_, _, _| Some(9.0) };
    for yaw in (0..360).step_by(7) {
        for pitch in (-80..=80).step_by(5) {
            let mut o = Orbit::new(12.0);
            let w = standing(yaw as f32, pitch as f32);
            let at = o.frame(&w, None, false, DT, &around).at;
            assert!(is_in(at, &body), "{yaw} {pitch}: {at}");
            assert!(at.z > 0.2 && at.z < 2.0, "{yaw} {pitch}: {at}");
        }
    }
}

#[test]
fn the_body_turns_the_short_way_within_a_fifth_of_a_second() {
    let time = |from: f64, to: f64, dt: f64| {
        let (mut h, mut t) = (from, 0.0);
        while wrap(to - h).abs() > 1e-9 {
            let next = turned(h, to, dt);
            assert!(wrap(to - next).abs() < wrap(to - h).abs(), "{h} -> {next}");
            (h, t) = (next, t + dt);
            assert!(t < 1.0);
        }
        t
    };
    for dt in [1.0 / 30.0, 1.0 / 60.0, 1.0 / 240.0] {
        let (half, quarter) = (time(0.0, 180.0, dt), time(10.0, 100.0, dt));
        assert!((0.12..=0.24).contains(&half), "{dt}: {half}");
        assert!((0.10..=0.21).contains(&quarter), "{dt}: {quarter}");
    }
    // over north, not round by the south
    assert!(wrap(turned(350.0, 10.0, 0.02) - 350.0) > 0.0);
    assert!(wrap(turned(10.0, 350.0, 0.02) - 10.0) < 0.0);
}

/// Running north and turned back south: always along the heading, never sideways or
/// backwards, and at full pace again soon.
#[test]
fn the_walker_goes_where_the_body_faces() {
    let (mut h, mut v) = (0.0, DVec2::new(0.0, 4.2));
    for _ in 0..60 {
        h = turned(h, 180.0, DT);
        let before = v.length();
        v = stride(v, h, Some(180.0), 4.2, true, DT);
        let along = v.dot(looking(h, 0.0).truncate());
        assert!((along - v.length()).abs() < 1e-9, "sliding: {v:?} at {h}");
        assert!((v.length() - before).abs() <= STOP.0 * DT + 1e-9, "a jump of the speed");
    }
    assert!((v - DVec2::new(0.0, -4.2)).length() < 1e-6, "{v:?}");
    // the keys let go: to a stop, still facing there
    for _ in 0..60 {
        v = stride(v, h, None, 4.2, true, DT);
    }
    assert_eq!(v.length(), 0.0);
}

#[test]
fn the_wheel_goes_from_the_eyes_to_twelve_metres() {
    let mut d = NEAREST;
    for _ in 0..40 {
        d = zoomed(d, -1.0).unwrap();
    }
    assert_eq!(d, FURTHEST);
    let mut turns = 0;
    while let Some(nearer) = zoomed(d, 1.0) {
        assert!(nearer < d);
        (d, turns) = (nearer, turns + 1);
    }
    assert!((10..25).contains(&turns), "{turns}");
    // smoothly: no step of the camera over a few frames' share
    let mut o = Orbit::new(4.0);
    let mut last = o.frame(&standing(0.0, 0.0), None, false, DT, &open).at;
    o.want = 8.0;
    for _ in 0..90 {
        let at = o.frame(&standing(0.0, 0.0), None, false, DT, &open).at;
        assert!((at - last).length() < 0.8, "{at} after {last}");
        last = at;
    }
    assert!((last - HEAD).length() > 7.99);
}

/// A turn of the view is on the picture in the same frame, all the way round and at once.
#[test]
fn the_view_turns_at_once_about_a_head_that_stays() {
    let mut o = Orbit::new(4.0);
    o.frame(&standing(0.0, 0.0), None, false, DT, &open);
    for (yaw, pitch) in [(90.0, 0.0), (180.0, -75.0), (271.0, 70.0), (3.0, -20.0)] {
        let l = o.frame(&standing(yaw, pitch), None, false, DT, &open);
        assert_eq!((l.yaw, l.pitch, l.roll), (yaw, pitch, 0.0));
        let to_head = (HEAD - l.at).normalize();
        assert!((to_head - looking(yaw as f64, pitch as f64)).length() < 1e-9);
        assert!(((HEAD - l.at).length() - 4.0).abs() < 1e-9);
    }
}

#[test]
fn a_wall_brings_the_camera_in_at_once_and_lets_it_out_smoothly() {
    let mut o = Orbit::new(4.0);
    let w = standing(0.0, 0.0);
    let far = |l: Look| (l.at - HEAD).length();
    assert!(near(far(o.frame(&w, None, false, DT, &open)), 4.0));
    assert!(near(far(o.frame(&w, None, false, DT, &|_: DVec3, _: DVec3, len: f64| len.min(1.0))), 1.0), "in at once");
    let mut last = 1.0;
    for _ in 0..120 {
        let now = far(o.frame(&w, None, false, DT, &open));
        assert!(now >= last && now - last < 0.45, "{last} -> {now}");
        last = now;
    }
    assert!(near(last, 4.0), "{last}");
    // against the face: the figure would fill the picture from inside, and is not drawn
    o.frame(&w, None, false, DT, &|_: DVec3, _: DVec3, _: f64| 0.2);
    assert!(!o.shown);
    o.frame(&w, None, false, DT, &|_: DVec3, _: DVec3, _: f64| 0.2);
    for _ in 0..120 {
        o.frame(&w, None, false, DT, &open);
    }
    assert!(o.shown);
}

/// Up a kerb the camera glides; with a jump it goes, at once and all the way.
#[test]
fn a_kerb_is_smoothed_and_a_jump_is_not() {
    let mut o = Orbit::new(4.0);
    let mut w = standing(0.0, 0.0);
    let start = o.frame(&w, None, false, DT, &open).at.z;
    (w.height, w.head.z) = (0.14, HEAD.z + 0.14);
    let mut last = start;
    for _ in 0..60 {
        let z = o.frame(&w, None, false, DT, &open).at.z;
        assert!(z >= last - 1e-9 && z - last < 0.03, "{last} -> {z}");
        last = z;
    }
    assert!((last - start - 0.14).abs() < 0.002);
    let (mut lift, mut vz) = (0.0, 4.0);
    for _ in 0..24 {
        vz -= 9.81 * DT;
        lift += vz * DT;
        (w.height, w.head.z, w.vz) = (0.14 + lift, HEAD.z + 0.14 + lift, vz);
        let z = o.frame(&w, None, false, DT, &open).at.z;
        assert!((z - start - 0.14 - lift).abs() < 0.003, "{z} at {lift}");
    }
}

/// Sitting down moves the head half a metre in one frame: the camera takes a moment over it.
#[test]
fn sitting_down_is_a_glide() {
    let mut o = Orbit::new(3.0);
    let mut w = standing(0.0, -10.0);
    let mut last = o.frame(&w, None, false, DT, &open).at;
    (w.stand, w.head) = (Stand::Seat, HEAD + DVec3::new(0.5, 0.2, -0.4));
    for _ in 0..90 {
        let at = o.frame(&w, None, false, DT, &open).at;
        assert!((at - last).length() < 0.12, "{last} -> {at}");
        last = at;
    }
    assert!((last - (w.head - looking(0.0, -10.0) * 3.0)).length() < 0.01);
}

/// Out of the cab's camera: from where it was, and to the walker's own over a second.
#[test]
fn getting_up_starts_from_the_view_before() {
    let mut o = Orbit::new(4.0);
    let mut w = standing(350.0, -8.0);
    w.settling = true;
    let cab = Look { at: DVec3::new(0.4, 0.7, 1.3), yaw: 20.0, pitch: 3.0, roll: 2.0 };
    let first = o.frame(&w, Some(cab), false, DT, &open);
    assert!((first.at - cab.at).length() < 1e-6 && (first.yaw - cab.yaw).abs() < 1e-3);
    assert!((first.pitch - 3.0).abs() < 1e-5 && (first.roll - 2.0).abs() < 1e-5);
    let mut last = first;
    for _ in 0..70 {
        let l = o.frame(&w, Some(last), false, DT, &open);
        assert!((l.at - last.at).length() < 0.15 && wrap((l.yaw - last.yaw) as f64).abs() < 1.0);
        last = l;
    }
    assert_eq!((last.yaw, last.pitch, last.roll), (350.0, -8.0, 0.0));
}

#[test]
fn the_locked_mouse_puts_the_camera_over_the_right_shoulder() {
    let mut o = Orbit::new(4.0);
    o.lock = true;
    let w = standing(0.0, 0.0);
    let mut at = DVec3::ZERO;
    for _ in 0..120 {
        at = o.frame(&w, None, false, DT, &open).at;
    }
    assert!((at - DVec3::new(SHOULDER, -4.0, HEAD.z)).length() < 1e-3, "{at}");
    // a wall there keeps it at the head
    let shut = |_: DVec3, dir: DVec3, len: f64| if dir.x > 0.9 { 0.0 } else { len };
    assert!(o.frame(&w, None, false, DT, &shut).at.x.abs() < 1e-9);
}

// --- the camera where it is hard put: no jump from frame to frame, no wall come into

/// A run of the camera among `walls` on flat ground: `step(k)` is the walker of frame `k`.
/// The furthest the camera went in a frame over what the head and the turn of the view took it,
/// the furthest it came out again in one, and the nearest it came to a wall.
fn run(walls: &[Obb], dist: f64, n: usize, step: impl Fn(usize) -> Walker) -> (f64, f64, f64) {
    let around = Surroundings {
        walls: walls.to_vec(),
        solids: &no_solids,
        rooms: Vec::new(),
        aboard: false,
        feet: 0.0,
        floor: &|_, _, _| Some(0.0),
    };
    let mut o = Orbit::new(dist);
    let mut before: Option<f64> = None;
    let (mut most_in, mut most_out, mut gap) = (0.0f64, 0.0f64, f64::MAX);
    for k in 0..n {
        let w = step(k);
        let l = o.frame(&w, None, false, DT, &around);
        let far = (l.at - w.head).length();
        if let Some(was) = before {
            most_in = most_in.max(was - far);
            most_out = most_out.max(far - was);
        }
        before = Some(far);
        gap = walls.iter().map(|b| out_by(l.at, b)).fold(gap, f64::min);
        assert!(l.at.is_finite() && l.at.z >= OVER_GROUND - 1e-6, "{k}: {}", l.at);
    }
    (most_in, most_out, gap)
}

/// A house's corner beside the walker, one's back to a wall, a corner of two walls, between a
/// bus and a wall, under a shelter: all the way round, at the arrows' speed and at a quick
/// hand's, the camera moves in and out without a jump and is never in a wall.
#[test]
fn a_whole_turn_by_walls_has_no_jump() {
    let tall = (0.0, 9.0);
    let places: [(&str, Vec<Obb>); 5] = [
        ("a house's corner", vec![wall(6.0, -6.0, (5.0, 5.0), 0.0, tall)]),
        ("the back to a wall", vec![wall(0.0, -5.3, (20.0, 5.0), 0.0, tall)]),
        ("in a corner", vec![wall(0.0, -5.4, (20.0, 5.0), 0.0, tall), wall(-5.4, 0.0, (5.0, 20.0), 0.0, tall)]),
        ("between a bus and a wall", vec![wall(6.0, 0.0, (5.3, 30.0), 0.0, tall), wall(-2.0, 1.0, (1.25, 6.0), 0.0, (0.3, 3.0))]),
        (
            "in a shelter",
            vec![
                wall(0.0, -0.8, (1.9, 0.05), 0.0, (0.0, 2.4)),
                wall(-1.9, 0.0, (0.05, 0.8), 0.0, (0.0, 2.4)),
                wall(1.9, 0.0, (0.05, 0.8), 0.0, (0.0, 2.4)),
                wall(0.0, 0.0, (2.0, 0.9), 0.0, (2.4, 2.5)),
            ],
        ),
    ];
    for (what, walls) in &places {
        for (per_s, most) in [(90.0, 0.3), (240.0, 0.75)] {
            for pitch in [-25.0, -8.0, 5.0] {
                let n = (720.0 / per_s / DT) as usize;
                let (inwards, out, gap) = run(walls, USUAL, n, |k| standing((k as f64 * per_s * DT) as f32, pitch));
                assert!(inwards < most, "{what}, {per_s} deg/s, {pitch}: in by {inwards} in a frame");
                assert!(out < 0.4, "{what}, {per_s} deg/s, {pitch}: out by {out} in a frame");
                assert!(gap > SKIN - 0.06, "{what}, {per_s} deg/s, {pitch}: {gap} from a wall");
            }
        }
    }
}

/// Walking and running past the end of a wall, with the camera behind, beside and in front.
#[test]
fn a_walk_past_a_corner_has_no_jump() {
    // (a wall from the south up to y = 0, half a metre to the walker's left)
    let walls = [wall(-1.0, -20.0, (0.5, 20.0), 0.0, (0.0, 6.0))];
    for speed in [1.45, 4.2] {
        for yaw in [0.0, 40.0, 75.0, 90.0, 120.0, 180.0, 270.0] {
            let n = (12.0 / speed / DT) as usize;
            let (inwards, out, gap) = run(&walls, USUAL, n, |k| {
                let mut w = standing(yaw, -10.0);
                w.head.y = -6.0 + k as f64 * speed * DT;
                w
            });
            assert!(inwards < 0.35 && out < 0.4, "{speed} m/s, {yaw}: in {inwards}, out {out}");
            assert!(gap > SKIN - 0.06, "{speed} m/s, {yaw}: {gap}");
        }
    }
}

/// Standing still nothing moves; along a wall the camera does not tremble.
#[test]
fn a_camera_by_a_wall_does_not_tremble() {
    let walls = [wall(-1.0, 0.0, (0.5, 60.0), 0.0, (0.0, 6.0))];
    for yaw in [0.0, 3.0, 20.0, 60.0, 90.0, 200.0] {
        let still = run(&walls, USUAL, 90, |_| standing(yaw, -10.0));
        assert_eq!((still.0, still.1), (0.0, 0.0), "{yaw}");
        let along = run(&walls, USUAL, 200, |k| {
            let mut w = standing(yaw, -10.0);
            w.head.y = k as f64 * 1.45 * DT;
            w
        });
        assert!(along.0 < 1e-6 && along.1 < 1e-6, "{yaw}: {along:?}");
    }
}

/// The wall a turn brings behind the walker is felt before it is there, and one that stays
/// beside the view takes little of the distance.
#[test]
fn a_wall_beside_the_view_is_felt() {
    let edge = |at: f64| move |a: f64| if a >= at { 1.0 } else { 3.2 };
    assert!(near(felt(3.2, 25.0, 3.2, edge(26.0)), 3.2));
    assert!(near(felt(3.2, 25.0, 1.0, edge(0.0)), 1.0));
    let mut last = 3.2;
    for k in 0..=250 {
        let at = 25.0 - k as f64 * 0.1;
        let room = felt(3.2, 25.0, edge(at)(0.0), edge(at));
        assert!(room <= last + 1e-9 && last - room < 0.03, "{at}: {last} -> {room}");
        last = room;
    }
    assert!(near(last, 1.0));
}

#[test]
fn in_a_double_decker_the_camera_stays_under_the_other_deck() {
    // (an SD202: the lower deck's floor at 0.505 m, its ceiling at 2.40 m)
    let bus = |z1: f64| Obb {
        center: DVec2::ZERO,
        half: DVec2::new(1.25, 5.0),
        heading: 0.0,
        z0: 0.0,
        z1,
        velocity: DVec2::ZERO,
        mass: 0.0,
        pole: None,
        id: 1,
    };
    assert!(Surroundings::cabin(&bus(4.06), 0.505).z1 < 2.36);
    assert!(Surroundings::cabin(&bus(4.06), 2.46).z1 < 4.0);
    assert!((Surroundings::cabin(&bus(3.1), 0.35).z1 - 2.3).abs() < 1e-9);
}
