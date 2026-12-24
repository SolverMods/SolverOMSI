//! That one thing goes over into the next without a jerk, and that sitting, holding on and
//! kneeling are alive as well: what the game showed of her once she walked about in it.

use super::tests::{Walker, drone, seated};
use super::*;

const DT: f32 = 1.0 / 60.0;

/// The largest of something, and when and where it was.
#[derive(Debug, Clone, Default)]
struct Most(f32, String);

impl Most {
    fn see(&mut self, v: f32, what: impl FnOnce() -> String) {
        if v > self.0 {
            *self = Most(v, what());
        }
    }
}

/// The body's joints from frame to frame: how far one goes in a frame of a sixtieth, and how
/// much that differs from the frame before (cm; the person's frame).
#[derive(Default)]
struct Steps {
    last: Vec<Vec3>,
    moved: Vec<Vec3>,
    step: Most,
    change: Most,
}

/// What hangs on her: it is not what jerks.
fn hangs(n: &str) -> bool {
    [
        "Tail", "Canister", "Needle", "Hair", "Bang", "Cape", "Lace", "Zip", "Root",
    ]
    .iter()
    .any(|p| n.starts_with(p))
}

impl Steps {
    fn see(&mut self, ch: &Character, s: &CharacterState, t: f32) {
        let now: Vec<Vec3> = s.joints.iter().map(|x| x.p).collect();
        if self.last.len() == now.len() {
            let moved: Vec<Vec3> = now.iter().zip(&self.last).map(|(a, b)| *a - *b).collect();
            for (k, v) in moved.iter().enumerate() {
                let n = &ch.joints[k].name;
                if hangs(n) {
                    continue;
                }
                self.step
                    .see(v.length() * 1e2, || format!("{n} at {t:.2} s"));
                if let Some(w) = self.moved.get(k) {
                    self.change
                        .see((*v - *w).length() * 1e2, || format!("{n} at {t:.2} s"));
                }
            }
            self.moved = moved;
        }
        self.last = now;
    }

    /// The floor she is put on went up by so much less (m): she comes after.
    fn lift(&mut self, by: f32) {
        self.last.iter_mut().for_each(|p| p.z += by);
    }

    /// Before the next stage of a way.
    fn next(&mut self) -> (Most, Most) {
        (
            std::mem::take(&mut self.step),
            std::mem::take(&mut self.change),
        )
    }
}

#[test]
fn character_lifts_her_feet_without_a_jerk() {
    let Some(ty) = drone() else { return };
    let ch = ty.character.as_ref().unwrap();
    // (seconds, m/s, a jump, the largest step and change allowed: cm in a sixtieth)
    let way: [(&str, f32, f64, bool, [f32; 2]); 13] = [
        ("standing", 2.0, 0.0, false, [2.0, 1.0]),
        ("setting off", 1.0, 1.4, false, [9.0, 5.5]),
        ("walking", 6.0, 1.4, false, [7.0, 4.5]),
        ("stopping", 2.0, 0.0, false, [8.0, 7.0]),
        ("setting off briskly", 1.0, 2.0, false, [14.5, 9.0]),
        ("briskly", 5.0, 2.0, false, [10.0, 5.5]),
        ("running off", 1.0, 3.8, false, [14.0, 11.0]),
        ("running", 5.0, 3.8, false, [11.0, 9.0]),
        ("landing from a jump", 1.0, 3.8, true, [11.0, 9.5]),
        ("running on", 1.0, 3.8, false, [11.0, 9.0]),
        ("stopping from the run", 2.0, 0.0, false, [11.0, 8.0]),
        ("a jump on the spot", 1.0, 0.0, true, [10.0, 10.0]),
        ("strolling", 4.0, 0.7, false, [7.0, 7.0]),
    ];
    let mut bad = Vec::new();
    let (mut most, mut names) = (
        vec![[0.0f32; 2]; way.len()],
        vec![[String::new(), String::new()]; way.len()],
    );
    for seed in [4, 5, 6, 7] {
        let (mut w, mut steps, mut t) = (Walker::new(ch, seed), Steps::default(), 0.0f32);
        for (n, (_, long, speed, jump, _)) in way.iter().enumerate() {
            // (down from the air: the knees give and spring back)
            let mut low = (0.0f32, if *jump { 2.2f32 } else { 0.0 });
            for _ in 0..(long / DT) as usize {
                for _ in 0..4 {
                    low.1 += (-low.0 * 85.0 - low.1 * 13.0) * DT * 0.25;
                    low.0 += low.1 * DT * 0.25;
                }
                let crouch = low.0.max(0.0);
                w.go_as(ch, *speed, 0.0, DT, |i| i.crouch = crouch);
                t += DT;
                steps.see(ch, &w.state, t);
            }
            let (a, b) = steps.next();
            for (k, m) in [a, b].into_iter().enumerate() {
                if m.0 > most[n][k] {
                    most[n][k] = m.0;
                    names[n][k] = format!("{} (seed {seed})", m.1);
                }
            }
        }
    }
    for ((what, .., allowed), (m, n)) in way.iter().zip(most.iter().zip(&names)) {
        println!(
            "{what:22} largest step {:5.1} cm, {:30} largest change of it {:5.1} cm, {}",
            m[0], n[0], m[1], n[1]
        );
        if m[0] > allowed[0] || m[1] > allowed[1] {
            bad.push(*what);
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

/// How a passenger sits: no wheel, the tips where they stood when she sat down.
fn passenger<'a>(ch: &Character, coil: &'a str) -> CharacterInput<'a> {
    let mut i = seated(ch, coil);
    i.bus = Bus::Moving;
    i
}

#[test]
fn character_hands_live_on_her_lap() {
    let Some(ty) = drone() else { return };
    let ch = ty.character.as_ref().unwrap();
    let b = &ch.body;
    for (what, gestures) in [("between gestures", false), ("with gestures", true)] {
        let mut s = CharacterState::new(ch, 9);
        let mut i = passenger(ch, "lap_left");
        i.gestures = gestures;
        s.settle(ch, &i);
        let mut frames: Vec<Vec<Vec3>> = Vec::new();
        for _ in 0..60 * 120 {
            // (as the game does it: the feet stay where it saw them last)
            i.feet = s
                .posed()
                .map(|q| q.ankle.map(|a| a - Vec3::Z * ch.rig.ankle_h));
            s.advance(ch, &i, DT);
            // (a joint and what is at its end: a finger that only turns moves as well)
            let mut now: Vec<Vec3> = s.joints.iter().map(|x| x.p).collect();
            now.extend(
                s.joints
                    .iter()
                    .zip(&ch.joints)
                    .map(|(x, j)| x.point(j.end - j.rest)),
            );
            frames.push(now);
        }
        let n = ch.joints.len();
        let quiet = |of: &[usize]| {
            let fast: Vec<f32> = frames
                .windows(2)
                .map(|w| {
                    of.iter()
                        .map(|&k| (w[1][k] - w[0][k]).length() / DT)
                        .fold(0.0, f32::max)
                })
                .collect();
            let mut half: Vec<f32> = fast
                .chunks(30)
                .map(|w| w.iter().sum::<f32>() / w.len() as f32)
                .collect();
            half.sort_by(f32::total_cmp);
            [half[0], half[half.len() / 2]].map(|v| v * 1e2)
        };
        let about = |k: usize| {
            frames
                .chunks(600)
                .map(|c| {
                    c.iter()
                        .map(|f| (f[k] - c[0][k]).length())
                        .fold(0.0, f32::max)
                })
                .fold(f32::MAX, f32::min)
                * 1e2
        };
        for side in 0..2 {
            let fingers: Vec<usize> = b.fingers[side].iter().map(|f| f[1] + n).collect();
            let (hand, ends) = (quiet(&[b.hand[side]]), quiet(&fingers));
            assert!(hand[0] > 0.08 && hand[1] > 0.6, "{what}, {side}: {hand:?}");
            assert!(ends[0] > 0.3 && ends[1] > 2.5, "{what}, {side}: {ends:?}");
            assert!(about(b.hand[side]) > 1.2, "{what}, {side}");
            println!(
                "{what}, {}: the hand's quietest half second {:.2} cm/s (half the time {:.2}), the fingers' {:.2} ({:.2}), the elbow's {:.2} ({:.2}); in ten seconds the wrist goes {:.1} cm at the least",
                ["left", "right"][side],
                quiet(&[b.hand[side]])[0],
                quiet(&[b.hand[side]])[1],
                quiet(&fingers)[0],
                quiet(&fingers)[1],
                quiet(&[b.fore[side]])[0],
                quiet(&[b.fore[side]])[1],
                about(b.hand[side]),
            );
        }
        println!(
            "{what}: head {:.2} ({:.2}), knees {:.2} ({:.2}), tips {:.2} ({:.2}) cm/s; in ten seconds the head goes {:.1} cm, a tip {:.1}",
            quiet(&[b.head])[0],
            quiet(&[b.head])[1],
            quiet(&b.shin)[0],
            quiet(&b.shin)[1],
            quiet(&b.tip.map(|k| k + n))[0],
            quiet(&b.tip.map(|k| k + n))[1],
            about(b.head),
            about(b.tip[0] + n).max(about(b.tip[1] + n)),
        );
    }
}

/// How deep the tail's pieces from the third on are in thighs, shins and hips (m), and which.
fn in_legs(ch: &Character, s: &CharacterState) -> Most {
    let caps = solve::capsules(ch, &s.joints);
    let mut most = Most::default();
    for &k in ch.body.tail.iter().skip(3) {
        let can = Some(k) == ch.body.canister;
        let t = &ch.tuning.tail;
        let r = if can { t.canister_radius } else { t.radius };
        let x = &s.joints[k];
        let end = x.point(ch.end(k) - ch.joints[k].rest);
        for c in solve::THIGHS.into_iter().chain(solve::SHINS) {
            for f in [0.0, 0.25, 0.5, 0.75, 1.0] {
                most.see(caps[c].depth(x.p.lerp(end, f), r), || {
                    format!("{} in {c}", ch.joints[k].name)
                });
            }
        }
    }
    most
}

#[test]
fn character_keeps_the_tail_out_of_her_legs_whatever_she_does() {
    let Some(ty) = drone() else { return };
    let ch = ty.character.as_ref().unwrap();
    let mut worst = Most::default();
    for name in ch
        .gestures()
        .filter(|n| n.starts_with("idle"))
        .map(str::to_string)
        .collect::<Vec<_>>()
    {
        let mut most = Most::default();
        for seed in 1..14 {
            let mut w = Walker::new(ch, seed);
            for _ in 0..90 + seed as usize * 11 {
                w.go(ch, 0.0, 0.0, DT);
            }
            w.state.play(ch, &name);
            if seed % 2 == 0 {
                w.state.tail.curl_now();
            }
            let mut t = 0.0;
            while w.state.playing(ch).is_some() {
                w.go(ch, 0.0, 0.0, DT);
                t += DT;
                let m = in_legs(ch, &w.state);
                most.see(m.0 * 1e2, || format!("{} at {t:.2} s, seed {seed}", m.1));
            }
        }
        println!("{name}: {:.1} cm ({})", most.0, most.1);
        worst.see(most.0, || format!("{name}: {}", most.1));
    }
    // down on her knees and up again
    let mut most = Most::default();
    for seed in 1..30 {
        let (mut w, mut low, mut slow) = (Walker::new(ch, seed), 0.0f32, 0.0f32);
        for n in 0..60 * 10 {
            let to = if (150..60 * 6).contains(&n) {
                0.47
            } else {
                0.0
            };
            slow += (to - slow) * (1.0 - (-DT * 9.0f32).exp());
            low += (slow - low) * (1.0 - (-DT / 0.07f32).exp());
            let crouch = low;
            if n % 130 == 40 + seed as usize {
                // (she curls it as well)
                w.state.tail.curl_now();
            }
            w.go_as(ch, 0.0, 0.0, DT, |i| i.crouch = crouch);
            let m = in_legs(ch, &w.state);
            most.see(m.0 * 1e2, || {
                format!("{} at {:.2} s, seed {seed}", m.1, n as f32 * DT)
            });
        }
    }
    println!("kneeling and getting up: {:.1} cm ({})", most.0, most.1);
    worst.see(most.0, || most.1.clone());
    assert!(worst.0 < 1.0, "{worst:?}");
}

#[test]
fn character_gets_up_over_her_feet() {
    let Some(ty) = drone() else { return };
    let ch = ty.character.as_ref().unwrap();
    for (what, own) in [("feet given", true), ("feet her own", false)] {
        // (what happens after she is up)
        for (then, speed, turn) in [
            ("stands", 0.0, 0.0),
            ("goes", 1.0, 0.0),
            ("turns and goes", 1.3, 150.0),
        ] {
            let (mut slip, mut from) = (Most::default(), [None::<DVec3>; 2]);
            let mut steps = Steps::default();
            for seed in 1..9 {
                let mut w = Walker::new(ch, seed);
                let sit = seated(ch, "lap_left");
                let mut feet = None;
                let off = 505 + seed as usize * 7;
                (steps.last, steps.moved) = Default::default();
                for n in 0..60 * 12 {
                    let t = n as f32 * DT;
                    let up = !(120..420).contains(&n);
                    let given = if own && (!up || w.state.pose.sit_amount() > 0.0) {
                        feet
                    } else {
                        None
                    };
                    if n > off {
                        let v = w.speed;
                        w.speed = v.max(speed * 0.7);
                        w.go_as(ch, speed, if n < off + 40 { turn } else { 0.0 }, DT, |j| {
                            j.feet = given;
                            j.bus = Bus::Standing;
                        });
                    } else {
                        let mut i = w.input();
                        (i.bus, i.feet) = (Bus::Standing, given);
                        if !up {
                            i.pose.activity = Activity::Sit;
                            i.pose.seat = sit.pose.seat;
                            i.pose.seat_pelvis = sit.pose.seat_pelvis;
                        }
                        // (the game tells where they are from the second frame on: she was put
                        // onto the seat before)
                        if n == 121 {
                            i.feet = None;
                        }
                        w.state.advance(ch, &i, DT);
                    }
                    feet = w
                        .state
                        .posed
                        .as_ref()
                        .map(|q| q.ankle.map(|a| a - Vec3::Z * ch.rig.ankle_h));
                    if n < 60 {
                        continue;
                    }
                    steps.see(ch, &w.state, t);
                    // (a tip that is on the floor stays there: only one in the air may go)
                    for side in 0..2 {
                        let k = ch.body.tip[side];
                        let end = w.state.joints[k].point(ch.end(k) - ch.joints[k].rest);
                        let f = &w.state.pose.feet[side];
                        if end.z > 0.004 || !f.planted {
                            from[side] = None;
                            continue;
                        }
                        let place = w.world(end);
                        let far = (place - *from[side].get_or_insert(place))
                            .truncate()
                            .length() as f32;
                        slip.see(far * 1e2, || {
                            format!("{} at {t:.2} s, seed {seed}", ["left", "right"][side])
                        });
                    }
                }
                from = [None; 2];
            }
            println!(
                "{what}, {then}: a tip on the floor slides {:.1} cm ({}); largest step {:.1} cm ({}), change {:.1} cm ({})",
                slip.0, slip.1, steps.step.0, steps.step.1, steps.change.0, steps.change.1
            );
            assert!(slip.0 < 2.0 && steps.step.0 < 10.0 && steps.change.0 < 12.0);
        }
    }
}

#[test]
fn character_hands_do_not_flip() {
    let Some(ty) = drone() else { return };
    let ch = ty.character.as_ref().unwrap();
    let mut worst: Vec<(f32, String)> = Vec::new();
    for seed in 1..30 {
        let mut w = Walker::new(ch, seed);
        let mut rng = Rng::new(seed + 100);
        let sit = seated(ch, "lap_left");
        let (mut last, mut speed, mut turn, mut on_seat, mut until, mut what): (
            Vec<Vec3>,
            _,
            _,
            _,
            _,
            _,
        ) = (Vec::new(), 0.0, 0.0, false, 0, String::new());
        let mut most = Most::default();
        for n in 0..60 * 60 {
            if n >= until {
                until = n + (60.0 * rng.between([0.7, 7.0])) as usize;
                let r = rng.unit();
                on_seat = r < 0.25;
                speed = if on_seat {
                    0.0
                } else {
                    [0.0, 0.0, 0.8, 1.4, 2.0, 3.8][(rng.unit() * 6.0) as usize % 6]
                };
                turn = if rng.unit() < 0.4 {
                    (rng.unit() as f64 - 0.5) * 300.0
                } else {
                    0.0
                };
                what = format!(
                    "{what} | {:.1}: {}",
                    n as f32 * DT,
                    if on_seat {
                        "sit".into()
                    } else {
                        format!("{speed} {turn:.0}")
                    }
                );
                if what.len() > 60 {
                    what = what[what.len() - 60..].into();
                }
            }
            let sits = on_seat && w.speed < 0.05;
            let playing = w.state.playing(ch).unwrap_or("-").to_string();
            let turn = if sits || w.state.pose.sit_amount() > 0.0 {
                0.0
            } else {
                turn
            };
            let go = if w.state.pose.sit_amount() > 0.0 {
                0.0
            } else {
                speed
            };
            w.go_as(ch, go, turn, DT, |i| {
                i.gestures = true;
                i.bus = if sits { Bus::Standing } else { Bus::None };
                if sits {
                    i.pose.activity = Activity::Sit;
                    i.pose.seat = sit.pose.seat;
                    i.pose.seat_pelvis = sit.pose.seat_pelvis;
                }
            });
            let now: Vec<Vec3> = (0..2)
                .flat_map(|s| {
                    let j = &w.state.joints;
                    let f = ch.body.fingers[s][2][1];
                    let h = ch.body.hand[s];
                    // (against the wrist: a hand that turns, not an arm that swings)
                    [j[h].p, j[f].p - j[h].p]
                })
                .collect();
            if !last.is_empty() {
                for k in 0..4 {
                    most.see((now[k] - last[k]).length() * 1e2, || {
                        format!(
                            "{} at {:.2} s seed {seed}, {playing}, sit {:.2} walk {:.2}: {what}",
                            ["left wrist", "left fingers", "right wrist", "right fingers"][k],
                            n as f32 * DT,
                            w.state.pose.sit,
                            w.state.pose.walk
                        )
                    });
                }
            }
            last = now;
        }
        worst.push((most.0, most.1));
    }
    worst.sort_by(|a, b| b.0.total_cmp(&a.0));
    for w in worst.iter().take(3) {
        println!("{:.1} cm {}", w.0, w.1);
    }
    // (twelve in a sixtieth of a second is an arm dropped from her face as she runs off)
    assert!(worst[0].0 < 14.0, "{}", worst[0].1);
}

/// How deep her hands and cuffs are in the tail as it lies on her lap (cm), and what in what.
fn in_coil(ch: &Character, s: &CharacterState) -> [Most; 2] {
    let (b, t) = (&ch.body, &ch.tuning);
    let j = &s.joints;
    let mut out = [Most::default(), Most::default()];
    for &k in &b.tail {
        let r = if Some(k) == b.canister {
            t.tail.canister_radius
        } else {
            t.tail.radius
        };
        let x = &j[k];
        let piece = chain::Capsule {
            a: x.p,
            b: x.point(ch.end(k) - ch.joints[k].rest),
            ra: r,
            rb: r,
        };
        for side in 0..2 {
            let mut see = |what: &str, a: Vec3, b: Vec3, r: f32| {
                for f in [0.0, 0.33, 0.67, 1.0] {
                    out[side].see(piece.depth(a.lerp(b, f), r) * 1e2, || {
                        format!("{what} in {}", ch.joints[k].name)
                    });
                }
            };
            let (e, w) = (j[b.fore[side]].p, j[b.hand[side]].p);
            see("cuff", e.lerp(w, 0.6), w, 0.085);
            for f in &b.fingers[side] {
                let [a, c] = f.map(|k| &j[k]);
                see("palm", w, a.p, 0.018);
                see("finger", a.p, c.p, 0.013);
                see(
                    "fingertip",
                    c.p,
                    c.point(ch.end(f[1]) - ch.joints[f[1]].rest),
                    0.012,
                );
            }
        }
    }
    out
}

/// Hands that lie on her lap lie on the tail that lies there as well, not in it, whatever hands
/// and legs do; and her boots keep out of each other when she crosses them.
#[test]
fn character_hands_rest_on_the_tail_in_her_lap() {
    let Some(ty) = drone() else { return };
    let ch = ty.character.as_ref().unwrap();
    // (where the canister lies just where a hand does, the hand has further to go)
    for (coil, allowed) in [
        ("lap_left", 4.5),
        ("lap_right", 4.5),
        ("hug_left", 2.5),
        ("belt_left", 6.5),
    ] {
        let mut most = [Most::default(), Most::default()];
        let mut boots = Most::default();
        for seed in 1..6 {
            let mut s = CharacterState::new(ch, seed);
            let i = passenger(ch, coil);
            s.settle(ch, &i);
            for n in 0..60 * 90 {
                s.advance(ch, &i, DT);
                let when = |w: &str| format!("{w} at {:.1} s, seed {seed}", n as f32 * DT);
                for (m, x) in most.iter_mut().zip(in_coil(ch, &s)) {
                    m.see(x.0, || when(&x.1));
                }
                let caps = solve::capsules(ch, &s.joints);
                let [a, b] = solve::SHINS.map(|k| caps[k]);
                for f in 0..=10 {
                    let f = f as f32 * 0.1;
                    let deep = b.depth(a.a.lerp(a.b, f), a.ra + (a.rb - a.ra) * f);
                    boots.see(deep * 1e2, || when("a boot"));
                }
            }
        }
        println!(
            "{coil}: {:.1} and {:.1} cm in the tail ({}; {}), a boot {:.1} cm in the other ({})",
            most[0].0, most[1].0, most[0].1, most[1].1, boots.0, boots.1
        );
        assert!(most.iter().all(|m| m.0 < allowed), "{coil}");
        assert!(boots.0 < 2.0, "{coil}: {boots:?}");
    }
}

/// The pull of a bus that sets off, bends to the right and brakes, over and over (m/s², x right,
/// y forward).
fn ride(t: f32) -> Vec3 {
    let u = t % 16.0;
    let on = |from: f32, to: f32| smoothstep(0.0, 0.7, u - from) * smoothstep(0.0, 0.7, to - u);
    Vec3::new(
        2.2 * on(5.0, 8.0),
        1.3 * on(0.5, 3.0) - 2.8 * on(11.0, 13.5),
        0.0,
    )
}

#[test]
fn character_rides_along_alive() {
    let Some(ty) = drone() else { return };
    let ch = ty.character.as_ref().unwrap();
    let b = &ch.body;
    let (mut made, mut slip, mut steps) = (Vec::<String>::new(), Most::default(), Steps::default());
    let mut busy = 0;
    // (hips and tail, seen from between the feet: quiet, bending, braking)
    let mut sums = [[Vec3::ZERO; 2]; 3];
    let mut counts = [0.0f32; 3];
    let mut from = [None::<Vec3>; 2];
    let mut w = Walker::new(ch, 5);
    // (and the same person in a bus that goes on evenly: the tail wanders by itself as well)
    let mut even = Walker::new(ch, 5);
    let mut rides = Vec::new();
    for n in 0..60 * 320 {
        let t = n as f32 * DT;
        w.go_as(ch, 0.0, 0.0, DT, |i| {
            (i.bus, i.pose.hold, i.accel, i.gestures) = (Bus::Moving, 0.6, ride(t), true);
        });
        even.go_as(ch, 0.0, 0.0, DT, |i| {
            (i.bus, i.pose.hold, i.gestures) = (Bus::Moving, 0.6, true);
        });
        if t < 3.0 {
            continue;
        }
        steps.see(ch, &w.state, t);
        let j = &w.state.joints;
        let playing = w.state.playing(ch);
        if let Some(g) = playing {
            if made.last().is_none_or(|m| m != g) {
                made.push(g.to_string());
            }
            busy += 1;
        }
        let tips = b.tip.map(|k| j[k].point(ch.end(k) - ch.joints[k].rest));
        for side in 0..2 {
            if !w.state.pose.feet[side].planted {
                from[side] = None;
                continue;
            }
            let far = (tips[side] - *from[side].get_or_insert(tips[side]))
                .truncate()
                .length();
            slip.see(far * 1e2, || format!("at {t:.1} s"));
        }
        let u = t % 16.0;
        let what = if (9.5..10.5).contains(&u) {
            0
        } else if (6.2..7.3).contains(&u) {
            1
        } else if (12.2..12.8).contains(&u) {
            2
        } else {
            continue;
        };
        let mid = (tips[0] + tips[1]) * 0.5;
        sums[what][0] += j[b.hips].p - mid;
        let tail = |s: &CharacterState| super::tests::tip(ch, s) - s.joints[b.hips].p;
        sums[what][1] += tail(&w.state) - tail(&even.state);
        counts[what] += 1.0;
        if what == 0 {
            rides.push(j[b.hips].p.z);
        }
    }
    let at = |k: usize, of: usize| sums[k][of] / counts[k] * 1e2;
    let (bend, brake) = (at(1, 0) - at(0, 0), at(2, 0) - at(0, 0));
    let (tail_bend, tail_brake) = (at(1, 1) - at(0, 1), at(2, 1) - at(0, 1));
    let bumps = (rides.iter().copied().fold(f32::MIN, f32::max)
        - rides.iter().copied().fold(f32::MAX, f32::min))
        * 1e2;
    println!(
        "riding: {} gestures in {:.0} s (she makes one {:.0} % of the time): {made:?}\n  bending right the hips go {bend:.1} cm and the tail's end {tail_bend:.1}, braking {brake:.1} and {tail_brake:.1}; between them the hips go up and down by {bumps:.1} cm; tips slip {:.2} cm ({}); largest step {:.1} cm ({}), change {:.1} cm ({})",
        made.len(),
        317.0,
        busy as f32 / (317.0 * 60.0) * 100.0,
        slip.0,
        slip.1,
        steps.step.0,
        steps.step.1,
        steps.change.0,
        steps.change.1,
    );
    let hands = made.iter().filter(|m| m.starts_with("idle_")).count();
    assert!(made.len() > 12 && hands > 4, "{made:?}");
    for big in [
        "idle_stretch",
        "idle_hips",
        "idle_arms_crossed",
        "idle_bow",
        "idle_cat",
    ] {
        assert!(!made.iter().any(|m| m == big), "{made:?}");
    }
    // the knees give, the hips go with it and the tail to the other side
    assert!(bend.z < -1.2 && brake.z < -2.0, "{bend} {brake}");
    assert!(bend.x < -3.0 && tail_bend.x > 4.0 && brake.y > 3.0 && tail_brake.y < -8.0);
    assert!(slip.0 < 0.3 && steps.step.0 < 11.5 && steps.change.0 < 4.0);
}

#[test]
fn character_waits_at_the_wheel_alive() {
    let Some(ty) = drone() else { return };
    let ch = ty.character.as_ref().unwrap();
    let b = &ch.body;
    let mut s = CharacterState::new(ch, 9);
    let mut i = super::alive_tests::at_the_wheel(ch, false, 0.0);
    i.gestures = false;
    s.settle(ch, &i);
    let mut frames: Vec<[Vec3; 10]> = Vec::new();
    for _ in 0..60 * 120 {
        s.advance(ch, &i, DT);
        let end = |k: usize| s.joints[k].point(ch.end(k) - ch.joints[k].rest);
        let side = |k: usize| {
            [
                s.joints[b.hand[k]].p,
                end(b.fingers[k][0][1]),
                end(b.fingers[k][2][1]),
                b.thumb[k].map_or(Vec3::ZERO, |t| end(t[1])),
                s.joints[b.upper[k]].p,
            ]
        };
        let (l, r) = (side(0), side(1));
        frames.push(std::array::from_fn(|k| if k < 5 { l[k] } else { r[k - 5] }));
    }
    for (k, side) in ["left", "right"].iter().enumerate() {
        let of = |n: usize| {
            // (how far it goes in ten seconds, the least and in the middle)
            let mut far: Vec<f32> = frames
                .chunks(600)
                .map(|c| {
                    c.iter()
                        .map(|f| f[k * 5 + n].distance(c[0][k * 5 + n]))
                        .fold(0.0, f32::max)
                        * 1e2
                })
                .collect();
            far.sort_by(f32::total_cmp);
            [far[0], far[far.len() / 2]]
        };
        // (the wheel is held all the time: what lives is the fingers and what is behind the hand)
        assert!(of(0)[1] < 0.1, "{side}: the wrist goes {:?}", of(0));
        assert!(of(1)[1] > 2.0 && of(3)[1] > 1.0 && of(4)[0] > 2.0, "{side}");
        println!(
            "waiting, {side}: in ten seconds the wrist goes {:.1?} cm at the least and half the time, the forefinger's end {:.1?}, the last finger's {:.1?}, the thumb's {:.1?}, the shoulder {:.1?}",
            of(0),
            of(1),
            of(2),
            of(3),
            of(4)
        );
    }
}

#[test]
fn character_jumps_at_a_run_from_any_part_of_a_stride() {
    let Some(ty) = drone() else { return };
    let ch = ty.character.as_ref().unwrap();
    // (over the floor, as a walker who jumps is moved: the pace of the legs goes down while she
    // hangs and is up again before she lands, and the air is a floor frame of its own)
    let ease = |u: f32| {
        let u = u.clamp(0.0, 1.0);
        u * u * (3.0 - 2.0 * u)
    };
    let long = 0.75;
    for start in (200..240).step_by(3) {
        let mut w = Walker::new(ch, 3);
        let mut steps = Steps::default();
        for n in 0..340 {
            let air = (n as f32 - start as f32) * DT;
            let flies = (0.0..long).contains(&air);
            if n > 60 {
                w.speed = 3.8;
                if flies {
                    w.speed *=
                        ease(1.0 - air / 0.24).max(ease((0.34 - (long - air)) / 0.27)) as f64;
                }
            }
            let speed = if n > 60 { w.speed } else { 3.8 };
            w.go_as(ch, speed, 0.0, DT, |i| {
                i.pose.frame = if flies { 9 } else { 0 }
            });
            steps.see(ch, &w.state, n as f32 * DT);
            if n < start - 5 {
                steps.next();
            }
        }
        let (step, change) = steps.next();
        println!("off in frame {start}: step {step:?}, change {change:?}");
        // (a tip was put down 88 cm on when she took off just after it had left the floor)
        assert!(step.0 < 13.0 && change.0 < 10.0, "{step:?} {change:?}");
    }
}

/// Up a kerb and down the next one, running round a bend: a game that slows her there, and puts
/// her up on it (or down) all at once.
#[test]
fn character_runs_over_kerbs() {
    let Some(ty) = drone() else { return };
    let ch = ty.character.as_ref().unwrap();
    for (speed, high) in [
        (3.8, 0.05),
        (3.8, 0.1),
        (3.8, 0.15),
        (2.0, 0.15),
        (1.4, 0.15),
    ] {
        let (mut most, mut slid) = ([Most::default(), Most::default()], Most::default());
        for seed in 0..12u32 {
            let (mut w, mut steps) = (Walker::new(ch, seed + 1), Steps::default());
            let (base, from) = (w.at.z, w.at.x + 0.31 * seed as f64);
            let floor = |q: DVec2| {
                let on = ((q.x - from) / 2.6).rem_euclid(2.0) < 1.0;
                Some(base + if on { high } else { 0.0 })
            };
            let mut stood: [Option<DVec3>; 2] = [None; 2];
            let mut slow = 0.0f32;
            for n in 0..60 * 20 {
                let t = n as f32 * DT;
                let to = if slow > 0.0 { speed * 0.84 } else { speed };
                slow -= DT;
                let was = w.at.z;
                let ahead = w.world(Vec3::Y * w.speed as f32 * DT);
                w.at.z = floor(ahead.truncate()).unwrap();
                if w.at.z != was {
                    slow = 0.3;
                }
                w.go_as(ch, to, 42.0, DT, |i| i.pose.floor = Some(&floor));
                steps.lift((was - w.at.z) as f32);
                steps.see(ch, &w.state, t);
                if t < 1.5 {
                    steps.next();
                }
                for side in 0..2 {
                    if !w.state.pose().planted(side) {
                        stood[side] = None;
                        continue;
                    }
                    let k = ch.body.tip[side];
                    let end = w.world(w.state.joints[k].point(ch.end(k) - ch.joints[k].rest));
                    let far = (end - *stood[side].get_or_insert(end)).truncate().length();
                    slid.see(far as f32 * 1e2, || {
                        format!("{side} at {t:.2} s, seed {seed}, of {:.2} m/s", w.speed)
                    });
                }
            }
            let (a, b) = steps.next();
            for (m, x) in most.iter_mut().zip([a, b]) {
                m.see(x.0, || format!("{} seed {seed}", x.1));
            }
        }
        println!(
            "over kerbs of {high} m at {speed} m/s: a tip slides {:.1} cm ({}); largest step {:.1} cm ({}), change {:.1} cm ({})",
            slid.0, slid.1, most[0].0, most[0].1, most[1].0, most[1].1
        );
        // (28, 22 and 28 cm with the tip lifted again that had just come down below the kerb)
        assert!(slid.0 < 14.0 && most[0].0 < 14.0 && most[1].0 < 16.0);
    }
}

/// Along a wall she has run into at an angle and turns away from: she goes along it, and not
/// where she looks.
#[test]
fn character_runs_along_a_wall() {
    let Some(ty) = drone() else { return };
    let ch = ty.character.as_ref().unwrap();
    for speed in [3.8, 2.0, 1.4] {
        for turn in [42.0, 20.0, -42.0] {
            let (mut most, mut slid) = ([Most::default(), Most::default()], Most::default());
            for seed in 0..12u32 {
                let (mut w, mut steps) = (Walker::new(ch, seed + 1), Steps::default());
                let away = f64::signum(turn);
                w.heading = -50.0 * away;
                let wall = w.at.x - away * (1.0 + 0.07 * seed as f64);
                let mut stood: [Option<DVec3>; 2] = [None; 2];
                for n in 0..60 * 6 {
                    let t = n as f32 * DT;
                    let turn = if w.heading * away < 0.0 && t > 0.8 {
                        turn
                    } else {
                        0.0
                    };
                    let mut stopped = 0.0;
                    w.go_as(ch, speed, turn, DT, |i| {
                        let over = ((wall - i.pose.origin.x) * away).max(0.0) * away;
                        if over != 0.0 {
                            i.pose.origin.x += over;
                            i.pose.velocity.x = 0.0;
                            stopped = over;
                        }
                    });
                    w.at.x += stopped;
                    steps.see(ch, &w.state, t);
                    for side in 0..2 {
                        if !w.state.pose().planted(side) {
                            stood[side] = None;
                            continue;
                        }
                        let k = ch.body.tip[side];
                        let end = w.world(w.state.joints[k].point(ch.end(k) - ch.joints[k].rest));
                        let far = (end - *stood[side].get_or_insert(end)).truncate().length();
                        slid.see(far as f32 * 1e2, || {
                            format!("{side} at {t:.2} s, seed {seed}, heading {:.0}", w.heading)
                        });
                    }
                }
                let (a, b) = steps.next();
                for (m, x) in most.iter_mut().zip([a, b]) {
                    m.see(x.0, || format!("{} seed {seed}", x.1));
                }
            }
            println!(
                "along a wall at {speed} m/s, turning {turn}: a tip slides {:.1} cm ({}); largest step {:.1} cm ({}), change {:.1} cm ({})",
                slid.0, slid.1, most[0].0, most[0].1, most[1].0, most[1].1
            );
            // (12.6 cm with her tips put down straight ahead of her as long as she went less than
            // 30 degrees to a side)
            assert!(slid.0 < 1.0 && most[0].0 < 13.0 && most[1].0 < 16.0);
        }
    }
}

/// How a point went over some time: how far it strays from its own path smoothed over 0.6 s
/// (cm, root of the mean square), how many swings of more than a centimetre there were, and how
/// far it went up and down in them (cm).
fn bounce(path: &[Vec3], hz: usize) -> (f32, usize, f32) {
    let half = hz * 3 / 10;
    let (mut sum, mut n, mut swings) = (0.0, 0, 0);
    let mut side = [0i32; 2];
    let mut rise = [0.0f32; 2];
    for k in half..path.len().saturating_sub(half) {
        let near = &path[k - half..=k + half];
        let off = path[k] - near.iter().sum::<Vec3>() / near.len() as f32;
        sum += off.length_squared();
        n += 1;
        rise = [rise[0].min(off.z), rise[1].max(off.z)];
        for (side, v) in side.iter_mut().zip([off.x, off.z]) {
            let now = if v.abs() > 0.01 { v.signum() as i32 } else { 0 };
            if now != 0 && now != *side {
                swings += 1;
                *side = now;
            }
        }
    }
    (
        (sum / n.max(1) as f32).sqrt() * 100.0,
        swings,
        (rise[1] - rise[0]) * 100.0,
    )
}

#[test]
fn character_tail_has_weight_and_no_spring() {
    let Some(ty) = drone() else { return };
    let ch = ty.character.as_ref().unwrap();
    let hz = 60;
    let (mut worst, mut most) = ([0.0f32; 5], 0);
    for (k, (what, speed, turn)) in [
        ("stopping from a walk", 1.4, 0.0),
        ("stopping from a run", 3.8, 0.0),
        ("after a turn", 0.0, 340.0),
    ]
    .into_iter()
    .enumerate()
    {
        let (mut rest, mut swings, mut going, mut rise) = (0.0f32, 0, 0.0f32, 0.0f32);
        for seed in 1..=6 {
            let mut w = super::tests::Walker::new(ch, seed);
            let mut run = |secs: f32, speed: f32, turn: f64| -> Vec<Vec3> {
                (0..(secs * hz as f32) as usize)
                    .map(|_| {
                        w.state.tail.no_quick();
                        w.go(ch, speed as f64, turn, 1.0 / hz as f32);
                        super::tests::tip(ch, &w.state) - w.state.joints[ch.body.hips].p
                    })
                    .collect()
            };
            run(2.0, 0.0, 0.0);
            if speed > 0.0 {
                run(2.5, speed, 0.0);
                let steady = run(2.0, speed, 0.0);
                let b = bounce(&steady, hz);
                (going, rise) = (going.max(b.0), rise.max(b.2));
            } else {
                run(0.5, 0.0, turn);
            }
            // (from a run it takes her this long to stand)
            run(0.65, 0.0, 0.0);
            let (b, s, _) = bounce(&run(3.0, 0.0, 0.0), hz);
            rest = rest.max(b);
            swings += s;
        }
        println!(
            "{what}: the tail's end strays {rest:.1} cm from its smooth path in the 3 s after, {:.1} swings; going it strays {going:.1} cm, up and down by {rise:.1} cm",
            swings as f32 / 6.0
        );
        most = most.max(swings);
        worst[k] = rest;
        if speed > 0.0 {
            worst[3 + k] = rise;
        }
    }
    // (as springy as it was once these were three to four times as much)
    assert!(most <= 3 * 6, "{most} swings in six stops");
    assert!(worst[..3].iter().all(|w| *w < 1.8), "{worst:?}");
    assert!(worst[3] < 7.0 && worst[4] < 13.0, "{worst:?}");
}
