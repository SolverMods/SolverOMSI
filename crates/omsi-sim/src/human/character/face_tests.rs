//! Her face through a day: at rest, on foot, at the wheel, through a crash, spoken to, looked at.

use super::face::*;
use super::tuning::Json;
use super::*;
use std::collections::BTreeMap;

fn file() -> serde_json::Value {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../character/content/character.json");
    std::fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn tuning() -> Tuning {
    Tuning::read(&Json(file()))
}

/// What goes on, by its name, `t` seconds into it.
fn scene(name: &str, t: f32) -> (CharacterInput<'static>, About) {
    let mut i = CharacterInput::default();
    i.face.hour = 12.0;
    let mut a = About { eyes: Vec3::new(0.0, 0.1, 1.64), idle: t, ..Default::default() };
    match name {
        // (something happens now and then)
        "stand" => a.idle = t % 40.0,
        "watched" => i.viewer = Some(Vec3::new(0.3, 1.9, 1.7)),
        "walk" => (a.walking, a.idle) = (true, 0.0),
        "run" => (a.walking, a.running, a.effort, a.idle) = (true, t % 40.0 < 25.0, smoothstep(0.0, 9.0, t % 40.0), 0.0),
        "drive" => {
            i.bus = Bus::Moving;
            i.pose.look = Some(Vec3::new(0.0, 20.0, 1.6));
            i.bus_turn = if t % 30.0 > 22.0 { 18.0 * (t * 0.05).sin().signum() } else { 0.0 };
            i.accel.y = if t % 45.0 > 43.0 { -5.0 } else { 0.4 };
            a.idle = 0.0;
        }
        "wait" => {
            i.bus = Bus::Standing;
            i.boarding = t % 50.0 > 30.0;
            a.idle = 0.0;
        }
        "bored" => a.idle = 60.0 + t,
        "night" => (i.face.hour, a.idle) = (23.8, 60.0 + t),
        "talk" => {
            i.face.talking = (t % 12.0 < 8.0).then(|| 0.5 + 0.5 * (t * 3.1).sin());
            a.idle = 0.0;
        }
        "crash" => {
            i.bus = Bus::Moving;
            i.shock = if (4.0..4.05).contains(&(t % 60.0)) { 1.0 } else if (40.0..40.05).contains(&(t % 60.0)) { 0.5 } else { 0.0 };
            a.idle = 0.0;
        }
        _ => unreachable!("{name}"),
    }
    (i, a)
}

const SCENES: [&str; 10] = ["stand", "watched", "walk", "run", "drive", "wait", "bored", "night", "talk", "crash"];

/// A face on its own, with a head that follows as the body's does.
struct Her {
    t: Tuning,
    face: Living,
    head: Vec2,
    time: f32,
}

impl Her {
    fn new(seed: u32) -> Her {
        let t = tuning();
        Her { face: Living::new(&t, seed), t, head: Vec2::ZERO, time: 0.0 }
    }

    fn step(&mut self, scene_: &str, clip: &Played, dt: f32) -> Weights {
        let (input, mut about) = scene(scene_, self.time);
        self.head += (self.face.head_goal() - self.head) * ease_k(dt, 0.14);
        about.head = self.head;
        self.face.advance(&self.t, &input, &about, clip, dt);
        self.time += dt;
        self.face.shown()
    }

    fn go(&mut self, scene: &str, dt: f32) -> Weights {
        self.step(scene, &Played::default(), dt)
    }
}

#[test]
fn character_face_names_are_in_order() {
    for (k, s) in ALL.into_iter().enumerate() {
        assert_eq!(s as usize, k);
        assert_eq!(S::named(NAMES[k]), Some(s));
        let m = s.mirrored();
        assert_eq!(m.mirrored(), s);
        assert_eq!(NAMES[m as usize], NAMES[k].replace("Left", "#").replace("Right", "Left").replace('#', "Right"));
    }
    assert!(LOOKS.iter().enumerate().all(|(k, l)| l.0 as usize == k));
}

/// Everything the file says of her face means something.
#[test]
fn character_face_file_has_no_slips() {
    let v = file();
    for (mood, m) in v.pointer("/face/moods").and_then(|m| m.as_object()).into_iter().flatten().filter(|(k, _)| !k.starts_with('_')) {
        assert!(LOOKS.iter().any(|l| l.1 == mood), "no mood {mood}");
        for s in m.get("shapes").and_then(|s| s.as_object()).into_iter().flat_map(|s| s.keys()) {
            assert!(S::named(s).is_some(), "{mood}: no shape {s}");
        }
    }
    for (moment, m) in v.pointer("/face/when").and_then(|m| m.as_object()).into_iter().flatten().filter(|(k, _)| !k.starts_with('_')) {
        assert!(WHEN.iter().any(|w| w.0 == moment), "no moment {moment}");
        assert!(m.as_object().unwrap().keys().all(|k| LOOKS.iter().any(|l| l.1 == k)), "{moment}: {m}");
    }
}

#[test]
fn character_face_blinks_like_somebody_alive() {
    for (seed, scene) in [(1, "stand"), (2, "stand"), (3, "drive"), (4, "bored")] {
        let dt = 1.0 / 120.0;
        let mut her = Her::new(seed);
        let (mut begins, mut depth, mut closing, mut opening, mut uneven) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), 0);
        let (mut peak, mut from, mut top) = (0.0f32, 0.0, 0.0);
        let mut shut = false;
        for n in 0..600 * 120 {
            her.go(scene, dt);
            let now = n as f32 * dt;
            // (the blink itself, whatever the lids do besides)
            let [l, r] = her.face.blink();
            if !shut && l > 0.02 {
                (shut, peak, from, top) = (true, 0.0, now, now);
                begins.push(now);
            }
            if shut {
                uneven += ((l - r).abs() > 0.02) as usize;
                if l > peak {
                    (peak, top) = (l, now);
                }
                if l <= 0.02 {
                    shut = false;
                    depth.push(peak);
                    closing.push(top - from);
                    opening.push(now - top);
                }
            }
        }
        let gaps: Vec<f32> = begins.windows(2).map(|w| w[1] - w[0]).collect();
        let mean = gaps.iter().sum::<f32>() / gaps.len() as f32;
        let spread = (gaps.iter().map(|g| (g - mean).powi(2)).sum::<f32>() / gaps.len() as f32).sqrt();
        let avg = |v: &[f32]| v.iter().sum::<f32>() / v.len() as f32;
        let twice = gaps.iter().filter(|g| **g < 0.6).count();
        let half = depth.iter().filter(|d| **d < 0.8).count();
        let most = gaps.iter().fold(0.0f32, |a, b| a.max(*b));
        println!("{scene} {seed}: {:.1} blinks a minute, {mean:.2} s apart +-{spread:.2}, longest {most:.1}, {twice} double, {half} half; shut in {:.0} ms, open in {:.0} ms", begins.len() as f32 / 10.0, avg(&closing) * 1e3, avg(&opening) * 1e3);
        assert!((10.0..28.0).contains(&(begins.len() as f32 / 10.0)));
        assert!(spread / mean > 0.3 && most < 8.5, "{spread} {mean} {most}");
        // (two in a row are for those who are awake)
        assert!(twice > if scene == "bored" { 0 } else { 3 });
        assert!(half > 3 && half < depth.len() / 2);
        assert!(avg(&opening) > 1.4 * avg(&closing));
        assert!(uneven > begins.len());
    }
}

#[test]
fn character_face_is_never_a_sticker() {
    for scene in SCENES {
        let mut her = Her::new(11);
        let dt = 1.0 / 60.0;
        let mut film = Vec::new();
        for _ in 0..60 * 180 {
            film.push(her.go(scene, dt));
        }
        let moved = |w: &[Weights]| (0..SHAPES).map(|s| w.iter().map(|f| f[s]).fold(0.0f32, f32::max) - w.iter().map(|f| f[s]).fold(1.0f32, f32::min)).fold(0.0f32, f32::max);
        let mut all: Vec<f32> = film.windows(30).step_by(6).map(moved).collect();
        let still = all.iter().enumerate().min_by(|a, b| a.1.total_cmp(b.1)).unwrap().0 * 6;
        let wears: Vec<String> = ALL.iter().filter(|s| film[still][**s as usize] > 0.0).map(|s| format!("{s:?} {:.2}", film[still][*s as usize])).collect();
        all.sort_by(f32::total_cmp);
        println!("{scene:8} the most any shape moves within half a second: least {:.3}, middle {:.3}", all[0], all[all.len() / 2]);
        assert!(all[0] > 0.02, "{scene}: {} after {:.1} s with {wears:?}", all[0], still as f32 * dt);
    }
}

/// The most a shape may change in a second, as shown: a lid goes with the blink, brows and mouth
/// take their time.
fn speed(s: S) -> f32 {
    match s {
        // (where a blink comes down on a squint, that has to make way in less room than the lid goes)
        SquintL | SquintR => 52.0,
        BlinkL | BlinkR | WideL | WideR | BrowDownL | BrowDownR | BrowInner | DownL | DownR | UpL | UpR => 42.0,
        InL | InR | OutL | OutR => 34.0,
        Teeth | HappyL | HappyR | Cross | Rings | BrowOuterL | BrowOuterR => 33.0,
        _ => 26.0,
    }
}

#[test]
fn character_face_does_not_jump() {
    let mut fastest: BTreeMap<&str, f32> = BTreeMap::new();
    let mut slips = Vec::new();
    for fps in [30.0, 60.0, 144.0] {
        for scene in SCENES {
            let mut her = Her::new(5);
            let dt = 1.0 / fps;
            let mut was = her.go(scene, dt);
            for _ in 0..(fps * 150.0) as usize {
                let now = her.go(scene, dt);
                for s in ALL {
                    let v = (now[s as usize] - was[s as usize]).abs() / dt;
                    let f = fastest.entry(NAMES[s as usize]).or_default();
                    *f = f.max(v);
                    if v > speed(s) * 1.01 {
                        slips.push(format!("{scene} at {fps}: {s:?} {v:.1}/s"));
                    }
                }
                was = now;
            }
        }
    }
    println!("fastest (1/s): {}", fastest.iter().map(|(n, v)| format!("{n} {v:.0}")).collect::<Vec<_>>().join(", "));
    assert!(slips.is_empty(), "{} jumps: {:?}", slips.len(), &slips[..slips.len().min(12)]);
}

#[test]
fn character_face_lives_the_same_life_from_the_same_seed() {
    let film = |seed: u32, fps: usize| {
        let mut her = Her::new(seed);
        let mut out = Vec::new();
        for n in 0..fps * 60 {
            // (a head held still: how it moves is the body's, frame by frame)
            let (input, about) = scene("drive", (n / fps) as f32);
            her.face.advance(&her.t, &input, &about, &Played::default(), 1.0 / fps as f32);
            if (n + 1) % fps == 0 {
                out.push(her.face.shown());
            }
        }
        out
    };
    assert_eq!(film(7, 60), film(7, 60));
    let differ = |a: &[Weights], b: &[Weights]| a.iter().zip(b).map(|(a, b)| (0..SHAPES).map(|s| (a[s] - b[s]).abs()).fold(0.0f32, f32::max)).sum::<f32>() / a.len() as f32;
    let (slow, fast, other) = (differ(&film(7, 60), &film(7, 30)), differ(&film(7, 60), &film(7, 144)), differ(&film(7, 60), &film(8, 60)));
    println!("mean difference: 30 to 60 fps {slow:.4}, 144 to 60 fps {fast:.4}, another seed {other:.3}");
    assert!(slow < 0.03 && fast < 0.03 && other > 0.2);
}

#[test]
fn character_face_feels_everything_and_gets_over_it() {
    let mut seen: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    for (k, scene) in SCENES.into_iter().enumerate() {
        for seed in 0..3 {
            let mut her = Her::new(100 * seed + k as u32);
            let mut on: Vec<Mood> = Vec::new();
            for _ in 0..30 * 420 {
                her.go(scene, 1.0 / 30.0);
                let now: Vec<Mood> = her.face.moods().filter(|m| m.1 > 0.6).map(|m| m.0).collect();
                for m in now.iter().filter(|m| !on.contains(m)) {
                    seen.entry(format!("{m:?}")).or_default().0 += 1;
                }
                let gone: Vec<Mood> = on.iter().copied().filter(|m| !her.face.moods().any(|x| x.0 == *m && x.1 > 0.05)).collect();
                for m in &gone {
                    seen.entry(format!("{m:?}")).or_default().1 += 1;
                }
                on.retain(|m| !gone.contains(m));
                on.extend(now.into_iter().filter(|m| !on.contains(m)).collect::<Vec<_>>());
            }
        }
    }
    println!("came and went in 3.5 hours: {seen:?}");
    for l in LOOKS {
        let (came, went) = seen.get(&format!("{:?}", l.0)).copied().unwrap_or_default();
        assert!(came > 0 && went > 0, "{:?}: came {came}, went {went}", l.0);
    }
}

/// What the shapes make of an eye: how far the upper lid is from the lower at the nose, in the
/// middle and at the outer end (m), as `parts_head.py` has the shapes.
fn lids(w: &Weights, e: usize) -> [f32; 3] {
    let v = |s: S| w[s as usize + e];
    let (blink, squint, wide, up, down, brow, inner) = (v(BlinkL), v(SquintL), v(WideL), v(UpL), v(DownL), v(BrowDownL), w[BrowInner as usize]);
    [
        0.079 - 0.071 * blink - 0.0326 * squint + 0.0125 * wide - 0.006 * up - 0.012 * down - 0.0293 * brow,
        0.0865 - 0.0765 * blink - 0.041 * squint + 0.0125 * wide - 0.006 * up - 0.012 * down - 0.0145 * brow - 0.011 * inner,
        0.068 - 0.06 * blink - 0.034 * squint + 0.0125 * wide - 0.006 * up - 0.012 * down - 0.022 * inner,
    ]
}

fn wearable(w: &Weights, what: &str) {
    let v = |s: S| w[s as usize];
    for (a, b) in AGAINST {
        assert!(v(a).min(v(b)) < 0.02, "{what}: {a:?} {} with {b:?} {}", v(a), v(b));
    }
    let kinds = [v(HappyL).max(v(HappyR)), v(Cross), v(Rings)];
    assert!(kinds.iter().filter(|k| **k > 0.02).count() < 2, "{what}: {kinds:?}");
    for e in 0..2 {
        let other = w[HappyL as usize + e].max(v(Cross)).max(v(Rings));
        for s in [BlinkL, SquintL, WideL, UpL, DownL, InL, OutL, BrowDownL, BrowOuterL] {
            assert!(w[s as usize + e] + other < 1.03, "{what}: {s:?} {} with {other}", w[s as usize + e]);
        }
        if other < 0.02 {
            let gap = lids(w, e);
            assert!(gap.iter().all(|g| *g > 0.0), "{what}: eye {e} is inside out, {gap:?}: {w:?}");
        }
    }
    for s in [SmileL, SmileR, FrownL, FrownR, PressL, PressR, Pucker, Funnel, Jaw, Aa, Ee, Ih, Oh, Uu, Pp, Ff, Ss] {
        assert!(v(s) + v(Teeth) < 1.03, "{what}: {s:?} {} with the grin at {}", v(s), v(Teeth));
    }
    let sum = |list: &[(S, f32)]| list.iter().map(|&(s, k)| v(s) * k).sum::<f32>();
    assert!(sum(&OPENS) < OPEN * 1.01 && sum(&DRAWS) + SLIT * sum(&OPENS) / OPEN < DRAWN * 1.01, "{what}: open {} drawn {}", sum(&OPENS), sum(&DRAWS));
}

#[test]
fn character_face_shapes_never_fight() {
    for scene in SCENES {
        let mut her = Her::new(21);
        for _ in 0..60 * 240 {
            let w = her.go(scene, 1.0 / 60.0);
            wearable(&w, scene);
        }
    }
    // whatever a gesture asks for on top of whatever she feels
    let mut rng = Rng::new(3);
    let mut her = Her::new(4);
    for _ in 0..400 {
        let shapes: Vec<(S, f32)> = (0..6).map(|_| (ALL[(rng.unit() * SHAPES as f32) as usize % SHAPES], rng.unit())).collect();
        let scene = SCENES[(rng.unit() * 10.0) as usize % 10];
        for n in 0..60 {
            let on = smoothstep(0.0, 12.0, n as f32) * smoothstep(0.0, 12.0, 60.0 - n as f32);
            let now: Vec<(S, f32)> = shapes.iter().map(|&(s, v)| (s, v * on)).collect();
            let w = her.step(scene, &Played { shapes: &now, weight: on }, 1.0 / 60.0);
            wearable(&w, &format!("{scene} with {shapes:?}"));
        }
    }
}

#[test]
fn character_face_gives_way_to_a_gesture_and_comes_back() {
    let dt = 1.0 / 60.0;
    let mut her = Her::new(9);
    (0..600).for_each(|_| _ = her.go("stand", dt));
    let named = [(SmileL, 0.65), (BrowOuterL, 0.5), (OutR, 0.6), (BlinkL, 0.0), (BlinkR, 0.0)];
    let mut film = Vec::new();
    for n in 0..240 {
        let on = smoothstep(0.0, 20.0, n as f32) * smoothstep(0.0, 25.0, 240.0 - n as f32);
        let shapes = named.map(|(s, v)| (s, v * on));
        film.push(her.step("stand", &Played { shapes: &shapes, weight: on }, dt));
    }
    for w in &film[40..210] {
        for (s, v) in named {
            let slack = if s == OutR { 0.12 } else { 0.03 };
            assert!((w[s as usize] - v).abs() < slack, "{s:?}: {} for {v}", w[s as usize]);
        }
    }
    // the rest goes on living
    for (a, b) in [(BrowOuterR, BrowDownR), (WideL, SquintL), (WideR, SquintR), (SmileR, PressR)] {
        let way: Vec<f32> = film[40..210].iter().map(|w| w[a as usize] - w[b as usize]).collect();
        let far = way.iter().fold(f32::MIN, |x, y| x.max(*y)) - way.iter().fold(f32::MAX, |x, y| x.min(*y));
        assert!(far > 0.03, "{a:?} against {b:?} only goes {far}");
    }
    // and afterwards all of it is hers again
    let after: Vec<Weights> = (0..1200).map(|_| her.go("stand", dt)).collect();
    assert!(after[30..].iter().any(|w| w[BlinkL as usize] > 0.9));
    assert!(after[30..].iter().any(|w| w[OutL as usize] > 0.3));
    // other eyes come and go whole
    let mut most = 0.0f32;
    for n in 0..120 {
        let on = smoothstep(0.0, 20.0, n as f32) * smoothstep(0.0, 25.0, 120.0 - n as f32);
        let w = her.step("stand", &Played { shapes: &[(HappyL, on), (Teeth, on)], weight: on }, dt);
        most = most.max(w[HappyL as usize].min(w[Teeth as usize]));
        assert!(w[HappyR as usize] == 0.0);
    }
    assert!(most > 0.88, "{most}");
    (0..60).for_each(|_| _ = her.go("stand", dt));
    let w = her.go("stand", dt);
    assert!(w[HappyL as usize] == 0.0);
}

#[test]
fn character_face_does_not_move_all_at_once() {
    // how long after one another brows, lids and mouth are half way into a surprise
    let mut her = Her::new(31);
    let dt = 1.0 / 120.0;
    let (mut apart, mut n) = (0.0, 0);
    let mut half: [Option<f32>; 3] = [None; 3];
    let mut before = [0.0f32; 3];
    for k in 0..120 * 600 {
        let w = her.go("drive", dt);
        let surprised = her.face.moods().any(|m| m.0 == Mood::Surprised);
        let now = [w[BrowOuterL as usize].max(w[BrowOuterR as usize]), w[WideL as usize].max(w[WideR as usize]), w[Funnel as usize]];
        if !surprised {
            if let [Some(a), Some(b), Some(c)] = half {
                apart += [a, b, c].iter().fold(0.0f32, |x, y| x.max(*y)) - [a, b, c].iter().fold(f32::MAX, |x, y| x.min(*y));
                n += 1;
            }
            (half, before) = ([None; 3], now);
        } else {
            for i in 0..3 {
                if half[i].is_none() && now[i] > before[i] + [0.35, 0.35, 0.15][i] {
                    half[i] = Some(k as f32 * dt);
                }
            }
        }
    }
    println!("{n} surprises, the parts of the face {:.0} ms apart", apart / n as f32 * 1e3);
    assert!(n > 4 && (0.02..0.25).contains(&(apart / n as f32)));
}

#[test]
fn character_face_takes_any_nonsense() {
    let mut her = Her::new(1);
    let odd = [f32::NAN, f32::INFINITY, -1e9, 0.0, 1e9, 0.3];
    for n in 0..2000 {
        let v = |k: usize| odd[(n * 7 + k * 5) % 6];
        let mut i = CharacterInput { shock: 0.0, viewer: Some(Vec3::ZERO), person: Some(Vec3::ZERO), ..Default::default() };
        (i.face.hour, i.face.glare, i.face.talking) = (v(0), v(1), Some(v(2)));
        let a = About { eyes: Vec3::ZERO, effort: 1.0, idle: 1e6, ..Default::default() };
        her.face.advance(&her.t, &i, &a, &Played::default(), 0.25);
        assert!(her.face.shown().iter().all(|w| (0.0..=1.0).contains(w)), "{n}");
    }
}
