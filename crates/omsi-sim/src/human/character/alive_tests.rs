//! That she is alive, in numbers: never still, never jerking, never sliding, whatever she does.

use super::tests::{Walker, drone, seated, tip};
use super::*;

/// What she is doing for a minute.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Doing {
    Stand,
    StandAndGesture,
    Drive,
    WaitAtTheStop,
    Walk,
    Brisk,
    Run,
}

const ALL: [Doing; 7] = [
    Doing::Stand,
    Doing::StandAndGesture,
    Doing::Drive,
    Doing::WaitAtTheStop,
    Doing::Walk,
    Doing::Brisk,
    Doing::Run,
];
const DT: f32 = 1.0 / 60.0;

/// At the wheel, turning it a little.
pub(super) fn at_the_wheel<'a>(ch: &Character, moving: bool, t: f32) -> CharacterInput<'a> {
    let mut i = seated(ch, "lap_left");
    let hip = Vec3::new(0.0, -0.3, 0.52);
    let a = if moving { 0.35 * (t * 0.7).sin() } else { 0.0 };
    let at = [-1.0f32, 1.0].map(|k| {
        hip + Vec3::new(
            0.2 * k * a.cos(),
            0.45 + 0.2 * k * a.sin() * 0.5,
            0.36 - 0.2 * k * a.sin(),
        )
    });
    let (dir, palm) = (
        Vec3::new(0.0, 0.9, 0.2).normalize(),
        Vec3::new(0.0, 0.2, -0.9).normalize(),
    );
    i.pose.grips = Some([0, 1].map(|k| ch.wrist_for(k, at[k], dir, palm, 0.016)));
    i.pose.grip_frames = Some([(dir, palm); 2]);
    i.pose.look = moving.then_some(Vec3::new(0.0, 30.0, 1.3));
    i.bus = if moving { Bus::Moving } else { Bus::Standing };
    i.gestures = true;
    i
}

/// The joints' places through a minute of it, frame by frame (person's frame).
fn minute(ch: &Character, what: Doing, seed: u32) -> Vec<Vec<Vec3>> {
    let mut w = Walker::new(ch, seed);
    let mut out = Vec::new();
    for n in 0..60 * 64 {
        let t = n as f32 * DT;
        match what {
            Doing::Drive | Doing::WaitAtTheStop => {
                let i = at_the_wheel(ch, what == Doing::Drive, t);
                w.state.advance(ch, &i, DT);
            }
            Doing::StandAndGesture => {
                let mut i = w.input();
                i.gestures = true;
                w.state.advance(ch, &i, DT);
            }
            _ => w.go(
                ch,
                match what {
                    Doing::Walk => 1.4,
                    Doing::Brisk => 2.0,
                    Doing::Run => 3.8,
                    _ => 0.0,
                },
                0.0,
                DT,
            ),
        }
        if n >= 60 * 4 {
            out.push(w.state.joints.iter().map(|x| x.p).collect());
        }
    }
    out
}

/// What hangs on her: it always moves, and would hide a body that does not.
fn hangs(ch: &Character, k: usize) -> bool {
    let n = &ch.joints[k].name;
    [
        "Tail", "Canister", "Needle", "Hair", "Bang", "Cape", "Lace", "Zip", "Root",
    ]
    .iter()
    .any(|p| n.starts_with(p))
}

#[test]
fn character_is_never_still() {
    let Some(ty) = drone() else { return };
    let ch = ty.character.as_ref().unwrap();
    let body: Vec<usize> = (0..ch.joints.len()).filter(|&k| !hangs(ch, k)).collect();
    let all: Vec<usize> = (0..ch.joints.len()).collect();
    let one = |k: usize| vec![k];
    let b = &ch.body;
    for what in ALL {
        let frames = minute(ch, what, 31);
        // the largest speed of these joints in the quietest half second of the minute (m/s)
        let quietest = |of: &[usize]| {
            let fast: Vec<f32> = frames
                .windows(2)
                .map(|w| {
                    of.iter()
                        .map(|&k| (w[1][k] - w[0][k]).length() / DT)
                        .fold(0.0, f32::max)
                })
                .collect();
            fast.windows(30)
                .map(|w| w.iter().copied().fold(0.0, f32::max))
                .fold(f32::MAX, f32::min)
        };
        let (every, own) = (quietest(&all), quietest(&body));
        let (head, chest, elbow) = (
            quietest(&one(b.head)),
            quietest(&one(b.neck)),
            quietest(&[b.fore[0], b.fore[1]]),
        );
        // and how far head and hips get about in any ten seconds
        let about = |k: usize| {
            frames
                .chunks(600)
                .map(|c| {
                    c.iter()
                        .map(|f| (f[k] - c[0][k]).length())
                        .fold(0.0, f32::max)
                })
                .fold(f32::MAX, f32::min)
        };
        println!(
            "{what:?}: quietest half second: anything {:.1} cm/s, the body {:.1}, head {:.1}, shoulders {:.1}, elbows {:.1}; in ten seconds the head goes {:.1} cm, the hips {:.1}",
            every * 1e2,
            own * 1e2,
            head * 1e2,
            chest * 1e2,
            elbow * 1e2,
            about(b.head) * 1e2,
            about(b.hips) * 1e2
        );
        // (on a seat no tail swings)
        let seat = what == Doing::Drive || what == Doing::WaitAtTheStop;
        assert!(
            every > if seat { 0.0075 } else { 0.03 },
            "{what:?}: everything still, {every}"
        );
        assert!(
            own > if seat { 0.0055 } else { 0.007 },
            "{what:?}: the body still, {own}"
        );
        assert!(
            head > 0.003 && chest > 0.0005 && elbow > 0.002,
            "{what:?}: {head} {chest} {elbow}"
        );
        assert!(about(b.head) > 0.012, "{what:?}");
    }
}

#[test]
fn character_does_not_repeat_herself() {
    let Some(ty) = drone() else { return };
    let ch = ty.character.as_ref().unwrap();
    for what in [Doing::Stand, Doing::Drive] {
        let frames = minute(ch, what, 8);
        let (head, hips) = (ch.body.head, ch.body.hips);
        // the most alike two stretches of eight seconds, at least four apart
        let mut least = f32::MAX;
        for a in (0..frames.len() - 480).step_by(30) {
            for b in (a + 240..frames.len().saturating_sub(480)).step_by(30) {
                let far = (0..480)
                    .step_by(15)
                    .map(|k| {
                        (frames[a + k][head] - frames[b + k][head]).length()
                            + (frames[a + k][hips] - frames[b + k][hips]).length()
                    })
                    .fold(0.0, f32::max);
                least = least.min(far);
            }
        }
        println!(
            "{what:?}: the most alike eight seconds differ by {:.1} cm",
            least * 1e2
        );
        assert!(least > 0.008, "{what:?}: {least}");
    }
}

/// Stages of a way: seconds, speed, turning (degrees/s).
const TOUR: [(f32, f64, f64); 15] = [
    (3.0, 0.0, 0.0),
    (4.0, 1.4, 0.0),
    (1.0, 1.4, 90.0),
    (3.0, 1.4, 0.0),
    (2.5, 0.0, 0.0),
    (1.2, 0.0, 110.0),
    (2.0, 0.0, 0.0),
    (4.0, 3.8, 0.0),
    (1.5, 3.8, -60.0),
    (3.0, 0.0, 0.0),
    (3.0, 0.7, 25.0),
    (3.0, 2.4, 0.0),
    (3.0, 1.0, -40.0),
    (12.0, 0.0, 0.0),
    (4.0, 2.0, 0.0),
];

#[test]
fn character_goes_about_without_a_slip_or_a_jump() {
    let Some(ty) = drone() else { return };
    let ch = ty.character.as_ref().unwrap();
    for seed in [4, 5, 6] {
        let mut w = Walker::new(ch, seed);
        let mut from: [Option<DVec3>; 2] = [None; 2];
        let mut last: Option<Vec<Vec3>> = None;
        let mut before: Vec<Vec3> = vec![Vec3::ZERO; ch.joints.len()];
        let mut turns = vec![0u32; ch.joints.len()];
        let (mut slip, mut fast, mut jerky) =
            ((0.0f64, 0.0f32), (0.0f32, 0usize, 0.0f32), (0u32, 0usize));
        let mut t = 0.0;
        for (long, speed, turn) in TOUR {
            for _ in 0..(long / DT) as usize {
                w.go(ch, speed, turn, DT);
                t += DT;
                for side in 0..2 {
                    let k = ch.body.tip[side];
                    let end = w.world(w.state.joints[k].point(ch.end(k) - ch.joints[k].rest));
                    if !w.state.pose().planted(side) {
                        from[side] = None;
                        continue;
                    }
                    let far = (end - *from[side].get_or_insert(end)).truncate().length();
                    if far > slip.0 {
                        slip = (far, t);
                    }
                }
                let now: Vec<Vec3> = w.state.joints.iter().map(|x| x.p).collect();
                if let Some(last) = &last {
                    // as fast as she goes and a limb with her, no faster
                    let most = 4.6 + 2.6 * w.speed.max(speed) as f32 + 0.012 * turn.abs() as f32;
                    for k in 0..now.len() {
                        let v = (now[k] - last[k]) / DT;
                        if v.length() / most > fast.0 {
                            fast = (v.length() / most, k, t);
                        }
                        // back and forth from frame to frame: a tremble
                        if v.dot(before[k]) < 0.0 && v.length() > 0.12 && before[k].length() > 0.12
                        {
                            turns[k] += 1;
                            if turns[k] > jerky.0 {
                                jerky = (turns[k], k);
                            }
                        } else {
                            turns[k] = 0;
                        }
                        before[k] = v;
                    }
                }
                last = Some(now);
            }
        }
        println!(
            "a tour of {t:.0} s: tips slip {:.1} mm at the most (at {:.1} s); the fastest joint, {}, at {:.0} % of what is allowed (at {:.1} s); most reversals in a row {} ({})",
            slip.0 * 1e3,
            slip.1,
            ch.joints[fast.1].name,
            fast.0 * 100.0,
            fast.2,
            jerky.0,
            ch.joints[jerky.1].name
        );
        assert!(slip.0 < 0.01, "slips {slip:?}");
        assert!(fast.0 < 1.0, "{} jumps", ch.joints[fast.1].name);
        assert!(jerky.0 < 3, "{} trembles", ch.joints[jerky.1].name);
    }
}

#[test]
fn character_shifts_her_weight_and_puts_her_feet_elsewhere() {
    let Some(ty) = drone() else { return };
    let ch = ty.character.as_ref().unwrap();
    let mut w = Walker::new(ch, 11);
    let (mut legs, mut at, mut steps, mut was) = (Vec::new(), 0.0f32, 0, [true; 2]);
    let mut wide = [f32::MAX, f32::MIN];
    for n in 0..60 * 180 {
        w.go(ch, 0.0, 0.0, DT);
        let leg = w.state.life.now.leg;
        if legs.last().map(|l: &(i8, f32)| l.0) != Some(leg) {
            legs.push((leg, n as f32 * DT - at));
            at = n as f32 * DT;
        }
        for side in 0..2 {
            let down = w.state.pose().planted(side);
            steps += (was[side] && !down) as usize;
            was[side] = down;
        }
        let x = w.state.joints[ch.body.hips].p.x;
        wide = [wide[0].min(x), wide[1].max(x)];
    }
    println!(
        "in three minutes: {} changes, {steps} small steps, the hips from {:.1} to {:.1} cm; {:?}",
        legs.len() - 1,
        wide[0] * 1e2,
        wide[1] * 1e2,
        legs.iter().map(|l| (l.0, l.1.round())).collect::<Vec<_>>()
    );
    assert!(legs.windows(2).all(|l| l[0].0 != l[1].0));
    assert!((12..=31).contains(&legs.len()) && steps >= 5);
    assert!(
        legs.iter().skip(2).all(|l| (5.9..15.6).contains(&l.1)),
        "{legs:?}"
    );
    assert!(wide[0] < -0.035 && wide[1] > 0.035);
}

#[test]
fn character_turns_head_first_and_hips_last() {
    let Some(ty) = drone() else { return };
    let ch = ty.character.as_ref().unwrap();
    for speed in [0.0, 1.4] {
        let mut w = Walker::new(ch, 14);
        (0..240).for_each(|_| w.go(ch, speed, 0.0, DT));
        let way = |w: &Walker, k: usize| {
            let f = w.state.joints[k].r * Vec3::Y;
            w.heading as f32 + f.x.atan2(f.y).to_degrees()
        };
        let parts = [ch.body.head, ch.body.chest, ch.body.hips];
        // (against how each swings anyway)
        let start = w.heading as f32;
        let mut there = [None; 3];
        for n in 0..150 {
            w.go(ch, speed, if n < 60 { 120.0 } else { 0.0 }, DT);
            for (t, k) in there.iter_mut().zip(parts) {
                if t.is_none() && way(&w, k) - start > 60.0 {
                    *t = Some(n as f32 * DT);
                }
            }
        }
        let there = there.map(|t| t.expect("never got round"));
        println!(
            "{speed} m/s: a quarter turn has the head half way after {:.2} s, the chest {:.2}, the hips {:.2}",
            there[0], there[1], there[2]
        );
        assert!(there[0] < there[1] && there[1] < there[2], "{there:?}");
    }
}

#[test]
fn character_has_weight_when_she_starts_and_stops() {
    let Some(ty) = drone() else { return };
    let ch = ty.character.as_ref().unwrap();
    let mut w = Walker::new(ch, 15);
    let lean = |w: &Walker| {
        (w.state.joints[ch.body.chest].r * Vec3::Z)
            .y
            .asin()
            .to_degrees()
    };
    (0..120).for_each(|_| w.go(ch, 0.0, 0.0, DT));
    let stand = lean(&w);
    let mut start = f32::MIN;
    for _ in 0..40 {
        w.go(ch, 3.8, 0.0, DT);
        start = start.max(lean(&w));
    }
    (0..240).for_each(|_| w.go(ch, 3.8, 0.0, DT));
    let run = lean(&w);
    let (mut back, mut on, mut low) = (f32::MAX, f32::MIN, f32::MAX);
    for n in 0..180 {
        w.go(ch, 0.0, 0.0, DT);
        let l = lean(&w);
        if n < 60 {
            back = back.min(l);
        } else {
            on = on.max(l);
        }
        low = low.min(w.state.joints[ch.body.hips].p.z);
    }
    (0..240).for_each(|_| w.go(ch, 0.0, 0.0, DT));
    let high = w.state.joints[ch.body.hips].p.z;
    println!(
        "lean: standing {stand:.1}, setting off {start:.1}, running {run:.1}, stopping {back:.1} and then {on:.1} degrees; the hips sink {:.1} cm",
        (high - low) * 1e2
    );
    assert!(start > run + 2.0 && back < stand - 3.0 && on > stand && high - low > 0.02);
}

#[test]
fn character_goes_over_from_one_gait_to_another() {
    let j = r#"{"gaits": {"default": {"walk": {}, "run": {"stance": 0.35}},
        "line": {"walk": {"track": 0.0, "step": 0.7, "accent": 1.0, "knee_swing": 70, "arm_fwd": -10, "arm_back": 40}, "later": {"speed": "x"}, "_why": "a remark"},
        "none": {}, "odd": 7}, "gait_preset": "line"}"#;
    let t = Tuning::read(&Json(serde_json::from_str(j).unwrap()));
    let names: Vec<&str> = t.gaits.iter().map(|g| g.name.as_str()).collect();
    assert_eq!(names, ["default", "line"]);
    let (d, l) = (&t.gaits[0].keys, &t.gaits[1].keys);
    assert!(
        d.len() == 2
            && d[0].step == 0.64
            && d[1].speed == 3.8
            && d[1].stance == 0.35
            && d[1].elbow == 16.0
    );
    // (a second key point at a walk's speed is the same one again)
    assert!(l.len() == 1 && l[0].track == 0.0 && l[0].lift == d[0].lift);

    let Some(ty) = drone() else { return };
    let ch = ty.character.as_ref().unwrap();
    let track = d[0].track;
    let mut own = ch.tuning.clone();
    own.gaits = t.gaits;
    // (the type is shared by all tests: a second one with the gaits of above)
    let two = Character {
        joints: ch.joints.clone(),
        body: ch.body.clone(),
        meshes: Vec::new(),
        tuning: own,
        clips: Vec::new(),
        coils: ch.coils.clone(),
        shapes: ch.shapes.clone(),
        chains: dangle::find_chains(&ch.joints, &ch.tuning),
        rig: ch.rig.clone(),
    };
    let mut w = Walker::new(&two, 3);
    let (mut wide, mut most, mut knee) = ([Vec::new(), Vec::new()], 0.0f32, [0.0f32; 2]);
    let mut last: Option<Vec<Vec3>> = None;
    for n in 0..60 * 16 {
        let gait = if n < 60 * 8 { "default" } else { "line" };
        w.go_as(&two, 1.4, 0.0, DT, |i| i.gait = Some(gait));
        let now: Vec<Vec3> = w.state.joints.iter().map(|x| x.p).collect();
        if let Some(l) = &last {
            most = most.max(
                now.iter()
                    .zip(l)
                    .map(|(a, b)| (*a - *b).length() / DT)
                    .fold(0.0, f32::max),
            );
        }
        last = Some(now);
        let k = (n >= 60 * 8) as usize;
        if n % (60 * 8) > 60 * 3 {
            for side in 0..2 {
                if w.state.pose().planted(side) {
                    wide[k].push(w.state.joints[two.body.tip[side]].p.x.abs());
                }
                knee[k] = knee[k].max(w.state.posed().unwrap().knee_flex[side]);
            }
        }
    }
    let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len() as f32;
    println!(
        "default: tips {:.1} cm from the middle; line: {:.1} cm; the fastest joint going over {most:.1} m/s",
        mean(&wide[0]) * 1e2,
        mean(&wide[1]) * 1e2
    );
    assert!((mean(&wide[0]) - track).abs() < 0.015 && mean(&wide[1]) < 0.02);
    assert!(most < 7.5, "{most}");
}

#[test]
fn character_coil_lives_within_its_room() {
    let Some(ty) = drone() else { return };
    let ch = ty.character.as_ref().unwrap();
    for coil in ch.coils() {
        // the same life with the coil still and with it stirring
        let (mut still, mut alive) = (CharacterState::new(ch, 6), CharacterState::new(ch, 6));
        let quiet = CharacterInput {
            coil_stir: Some(0.0),
            ..seated(ch, coil)
        };
        let lively = seated(ch, coil);
        still.settle(ch, &quiet);
        alive.settle(ch, &lively);
        let (mut most, mut gone, mut last) = (0.0f32, 0.0f32, None);
        let (mut idle, mut longest) = (0.0f32, 0.0f32);
        for i in 0..60 * 60 {
            let shock = if i == 1800 { 0.6 } else { 0.0 };
            still.advance(ch, &CharacterInput { shock, ..quiet }, 1.0 / 60.0);
            alive.advance(ch, &CharacterInput { shock, ..lively }, 1.0 / 60.0);
            let off = tip(ch, &alive) - tip(ch, &still);
            let way = last.map(|l: Vec3| (off - l).length()).unwrap_or(0.0);
            gone += way;
            idle = if way < 0.0005 / 60.0 {
                idle + 1.0 / 60.0
            } else {
                0.0
            };
            longest = longest.max(idle);
            most = most.max(off.length());
            last = Some(off);
        }
        println!(
            "{coil:10} the end of the coil goes {:.1} cm away at the most and {:.0} cm a minute; quite still for {longest:.2} s at the longest",
            most * 100.0,
            gone * 100.0
        );
        assert!((0.008..0.0205).contains(&most), "{coil}: {most}");
        assert!(gone > 0.15 && longest < 0.5, "{coil}: {gone} {longest}");
    }
}

#[test]
fn character_folds_her_arms_round_not_through() {
    let Some(ty) = drone() else { return };
    let ch = ty.character.as_ref().unwrap();
    let (b, r) = (&ch.body, ch.tuning.forearm_radius);
    for outside in 0..2 {
        let mut w = Walker::new(ch, 4);
        (0..120).for_each(|_| w.go(ch, 0.0, 0.0, 1.0 / 60.0));
        let (mut trunk, mut arms, mut fast) = (0.0f32, 0.0f32, 0.0f32);
        for part in 0..2 {
            w.state.limbs.fold(part == 0, outside);
            for _ in 0..90 {
                let before: Vec<Vec3> = b.hand.iter().map(|&k| w.state.joints[k].p).collect();
                w.go(ch, 0.0, 0.0, 1.0 / 60.0);
                let j = &w.state.joints;
                let caps = solve::capsules(ch, j);
                let line = |s: usize, f: f32| {
                    (
                        j[b.fore[s]].p.lerp(j[b.hand[s]].p, f),
                        r[0] + (r[1] * 0.85 - r[0]) * f,
                    )
                };
                for s in 0..2 {
                    fast = fast.max((j[b.hand[s]].p - before[s]).length() * 60.0);
                    for f in [0.25, 0.5, 0.75, 1.0] {
                        let (p, r) = line(s, f);
                        trunk = [solve::CHEST, solve::WAIST, solve::HIPS]
                            .iter()
                            .map(|&c| caps[c].depth(p, r))
                            .fold(trunk, f32::max);
                    }
                }
                for n in 0..=16 {
                    let ((p, a), (q, c)) = (
                        line(0, (n % 4) as f32 / 4.0 + 0.25),
                        line(1, (n / 4).min(3) as f32 / 4.0 + 0.25),
                    );
                    arms = arms.max(a + c - (p - q).length());
                }
            }
        }
        println!(
            "folded, {} outside: {:.0} mm in the trunk, {:.0} mm through each other at the most, the hands at {fast:.1} m/s",
            ["left", "right"][outside],
            trunk * 1e3,
            arms * 1e3
        );
        assert!(trunk < 0.03 && arms < 0.05 && fast < 6.0);
    }
}

#[test]
fn character_arms_swing_clear_of_her() {
    let Some(ty) = drone() else { return };
    let ch = ty.character.as_ref().unwrap();
    for gait in ch.gaits() {
        for speed in [0.0, 1.4, 2.0, 3.8] {
            let (mut w, mut least, mut deep) = (Walker::new(ch, 14), f32::MAX, 0.0f32);
            for i in 0..60 * 20 {
                w.go_as(ch, speed, 0.0, 1.0 / 60.0, |n| n.gait = Some(gait));
                if i < 120 || !w.state.limbs.hangs() {
                    continue;
                }
                let j = &w.state.joints;
                let frame = solve::heading(j[ch.body.chest].r).inverse();
                let caps = solve::capsules(ch, j);
                for s in 0..2 {
                    let (sh, el, wr) = (
                        j[ch.body.upper[s]].p,
                        j[ch.body.fore[s]].p,
                        j[ch.body.hand[s]].p,
                    );
                    let a = frame * (el - sh).normalize();
                    least = least.min((a.x * SIDE[s]).asin().to_degrees());
                    for f in [0.5, 1.0] {
                        let r = ch.tuning.forearm_radius;
                        // (all but the trunk's and head's: hips, thigh, the bow)
                        for c in [solve::HIPS, solve::THIGHS[s]]
                            .into_iter()
                            .chain(solve::BOW..caps.len())
                        {
                            deep =
                                deep.max(caps[c].depth(el.lerp(wr, f), r[0] + (r[1] - r[0]) * f));
                        }
                    }
                }
            }
            println!(
                "{gait} at {speed} m/s: the arms are {least:.1} degrees out at the least, a cuff {:.1} mm in hips, thigh or bow at the most",
                deep * 1e3
            );
            assert!(
                least > 16.0 && deep < 0.02,
                "{gait} {speed}: {least} {deep}"
            );
        }
    }
}
