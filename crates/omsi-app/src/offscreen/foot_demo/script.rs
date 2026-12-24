//! What is done in a film of `OMSI_FOOT_DEMO`, act by act, and the list of the acts for the
//! captions.

/// What the walker does for a while.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Do {
    Stand,
    /// Goes, turning by so many degrees a second.
    Go { run: bool, curve: f64 },
    /// Turns on the spot to so many degrees to the right of where it faces, by a tap of a key.
    Turn(f64),
    Jump { run: bool },
    Kneel,
    Rise,
    Gesture(String),
    /// On the first free seat of the player's bus; standing in its aisle.
    Sit,
    Aboard,
    /// At the wheel, nothing asked for.
    Drive,
}

/// Its name is what the captions go by: a gesture's own, else one of a few words.
#[derive(Debug, Clone)]
pub(super) struct Act {
    pub name: String,
    pub secs: f32,
    pub what: Do,
}

/// What the words ask of a script.
#[derive(Debug, Clone, Default)]
pub(super) struct Wishes {
    /// The gesture of a script that has one.
    pub gesture: Option<String>,
    /// The gestures of a reel, in this order; none: all of them.
    pub only: Vec<String>,
    /// Degrees a second to the right, for every way gone.
    pub curve: Option<f64>,
}

/// A gesture there is, and how long it takes (s).
pub(super) type Clip = (String, f32);

pub(super) const SCRIPTS: [&str; 11] = ["all", "moves", "stand", "walk", "run", "gestures", "walks", "seat", "sitting", "bus", "wheel"];

/// Between two gestures of a reel (s): standing and seated, and walking, where a second of the
/// plain walk goes with it.
const REST: f32 = 1.2;
const REST_WALKING: f32 = 0.3;
/// The gestures at the wheel that suit a passenger (none that needs a wheel, a mirror or a kerb).
const PASSENGER: [&str; 14] = [
    "seat_shoulders", "seat_neck", "seat_sigh", "seat_smile", "seat_stretch_arm", "seat_goggles", "seat_thumbs", "seat_chin", "seat_bored", "seat_hum", "seat_eyeroll", "seat_sit_up", "seat_wave",
    "seat_hello",
];
/// `sitting` starts over so often: longer than any film.
const ROUNDS: usize = 8;

fn act(name: &str, secs: f32, what: Do) -> Act {
    Act { name: name.into(), secs, what }
}

fn gesture(name: &str, secs: f32) -> Act {
    act(name, secs, Do::Gesture(name.into()))
}

/// The gestures of a reel: of those whose names start with `kind` the ones asked for, or all.
fn reel<'a>(kind: &str, usual: Option<&[&str]>, wish: &Wishes, gestures: &'a [Clip]) -> Vec<&'a Clip> {
    let find = |n: &str| gestures.iter().find(|g| g.0 == n && n.starts_with(kind));
    if !wish.only.is_empty() {
        return wish
            .only
            .iter()
            .filter_map(|n| {
                let g = find(n);
                if g.is_none() {
                    log::warn!("OMSI_FOOT_DEMO: no gesture \"{n}\" for this reel here, left out");
                }
                g
            })
            .collect();
    }
    match usual {
        Some(names) => names.iter().filter_map(|n| find(n)).collect(),
        None => gestures.iter().filter(|g| g.0.starts_with(kind)).collect(),
    }
}

/// The acts of a script; `gestures`: those there are, `gentle`: the curve a long walk stays on
/// the free ground with. The last act goes on until the run ends.
pub(super) fn script(name: &str, wish: &Wishes, gestures: &[Clip], gentle: f64) -> Vec<Act> {
    let made = |suits: &str, secs: f32| gesture(wish.gesture.as_deref().filter(|g| gestures.iter().any(|n| n.0 == *g)).unwrap_or(suits), secs);
    let go = |run, curve: f64| Do::Go { run, curve: wish.curve.unwrap_or(curve) };
    let (standing, walking) = (|secs| act("standing", secs, Do::Stand), |secs, curve| act("walking", secs, go(false, curve)));
    let reel = |kind, usual| reel(kind, usual, wish, gestures).into_iter();
    // (every one as long as it takes, and a moment)
    let one_by_one = |kind, usual| reel(kind, usual).map(|g| gesture(&g.0, g.1 + REST));
    match name {
        "stand" => vec![standing(6.0), made("idle_stretch", 7.0), standing(30.0)],
        "walk" => vec![standing(1.5), walking(6.0, 24.0), made("walk_look", 6.0), walking(30.0, 24.0)],
        "run" => vec![standing(1.5), act("running", 12.0, go(true, 40.0)), act("stopping", 4.0, Do::Stand)],
        "gestures" => std::iter::once(standing(2.0)).chain(one_by_one("idle_", None)).chain([standing(2.0)]).collect(),
        "walks" => {
            let mut acts = vec![standing(1.5), walking(2.5, gentle)];
            for g in reel("walk_", None) {
                acts.extend([gesture(&g.0, g.1 + REST_WALKING), walking(1.0, gentle)]);
            }
            acts
        }
        "seat" => vec![act("aboard", 3.0, Do::Aboard), act("sitting_down", 8.0, Do::Sit), made("seat_shoulders", 7.0), act("getting_up", 5.0, Do::Aboard)],
        "sitting" => {
            let gestures: Vec<Act> = one_by_one("seat_", Some(&PASSENGER)).collect();
            let start = [act("aboard", 3.0, Do::Aboard), act("sitting_down", 5.0, Do::Sit)];
            start.into_iter().chain((0..ROUNDS).flat_map(|_| gestures.iter().cloned())).collect()
        }
        "bus" => vec![act("aboard", 60.0, Do::Aboard)],
        "wheel" => std::iter::once(act("driving", 3.0, Do::Drive)).chain(one_by_one("seat_", None)).chain([act("driving", 2.0, Do::Drive)]).collect(),
        _ => {
            let mut acts = if name == "moves" { vec![standing(2.0), walking(5.0, 28.0)] } else { vec![standing(3.0), made("idle_stretch", 6.0), walking(7.0, 28.0)] };
            acts.extend([
                act("stopping", 2.5, Do::Stand),
                act("turning", 2.5, Do::Turn(170.0)),
                act("running", 6.0, go(true, 42.0)),
                act("stopping", 3.0, Do::Stand),
                act("jump", 2.5, Do::Jump { run: false }),
                act("running", 1.5, go(true, 30.0)),
                act("run_jump", 1.6, Do::Jump { run: true }),
                act("stopping", 2.0, Do::Stand),
                act("kneeling", 3.0, Do::Kneel),
                act("getting_up", 2.0, Do::Rise),
                gesture("idle_peace", 5.0),
            ]);
            acts
        }
    }
}

/// When each act of a script begins, for the log (of a long one the first).
pub(super) fn plan(acts: &[Act]) -> String {
    let mut t = 0.0;
    let some = acts.len().min(26);
    let list: Vec<String> = acts[..some]
        .iter()
        .map(|a| {
            let at = format!("{t:.1} {}", a.name);
            t += a.secs;
            at
        })
        .collect();
    format!("{t:.1} s: {}{}", list.join(", "), if acts.len() > some { ", and so on" } else { "" })
}

/// The acts begun (when, s) as lines for the captions of a film whose first picture is of `from`
/// s: the seconds from there and the name, the one under way then at 0.
pub(super) fn acts_tsv(begun: &[(f32, String)], from: f32) -> String {
    let first = begun.iter().rposition(|a| a.0 <= from).unwrap_or(0);
    let mut out = String::new();
    for (t, name) in begun.iter().skip(first) {
        out += &format!("{:.2}\t{name}\n", (t - from).max(0.0));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn there() -> Vec<Clip> {
        let mut g: Vec<Clip> = [("idle_stretch", 5.0), ("idle_peace", 4.7), ("walk_look", 4.6), ("walk_back", 3.4), ("seat_drum", 5.0)].map(|(n, t)| (n.to_string(), t)).into();
        g.extend(PASSENGER.map(|n| (n.to_string(), 3.0)));
        g
    }

    fn names(acts: &[Act]) -> Vec<&str> {
        acts.iter().map(|a| a.name.as_str()).collect()
    }

    fn secs(acts: &[Act]) -> f32 {
        acts.iter().map(|a| a.secs).sum()
    }

    #[test]
    fn a_script_takes_the_gesture_asked_for_when_there_is_one() {
        let of = |g: &str| script("stand", &Wishes { gesture: Some(g.into()), ..Default::default() }, &there(), 12.0)[1].what.clone();
        assert_eq!(of("idle_peace"), Do::Gesture("idle_peace".into()));
        assert_eq!(of("idle_juggle"), Do::Gesture("idle_stretch".into()));
        assert!(secs(&script("all", &Wishes::default(), &there(), 12.0)) < 60.0);
    }

    #[test]
    fn a_reel_makes_its_gestures_one_after_another_as_long_as_each_takes() {
        let of = |s: &str, only: &[&str]| script(s, &Wishes { only: only.iter().map(|n| n.to_string()).collect(), ..Default::default() }, &there(), 12.0);
        let g = of("gestures", &[]);
        assert_eq!(names(&g), ["standing", "idle_stretch", "idle_peace", "standing"]);
        assert!((g[1].secs - 6.2).abs() < 1e-4 && (g[2].secs - 5.9).abs() < 1e-4);
        // the walk between them, on the curve that stays on the free ground
        let w = of("walks", &[]);
        assert_eq!(names(&w), ["standing", "walking", "walk_look", "walking", "walk_back", "walking"]);
        assert_eq!(w[3].what, Do::Go { run: false, curve: 12.0 });
        // only some, in the order asked for; none that is not there or does not go with it
        assert_eq!(names(&of("walks", &["walk_back", "walk_look"])), ["standing", "walking", "walk_back", "walking", "walk_look", "walking"]);
        assert_eq!(names(&of("wheel", &["seat_wave", "idle_peace", "seat_juggle", "seat_drum"])), ["driving", "seat_wave", "seat_drum", "driving"]);
        assert_eq!(of("wheel", &[]).len(), PASSENGER.len() + 3);
        // a passenger drums on no wheel, and goes on as long as any film
        let s = of("sitting", &[]);
        assert_eq!(names(&s[..3]), ["aboard", "sitting_down", "seat_shoulders"]);
        assert!(!names(&s).contains(&"seat_drum") && secs(&s) > 300.0);
    }

    #[test]
    fn moves_are_all_but_the_first_gesture() {
        let of = |s: &str| script(s, &Wishes { curve: Some(5.0), ..Default::default() }, &there(), 12.0);
        let (all, moves) = (of("all"), of("moves"));
        assert_eq!(names(&moves)[2..], names(&all)[3..]);
        assert_eq!(names(&moves)[..2], ["standing", "walking"]);
        assert!(moves.iter().all(|a| !matches!(a.what, Do::Go { curve, .. } if curve != 5.0)));
        for s in SCRIPTS {
            assert!(!of(s).is_empty() && of(s)[0].secs > 0.0, "{s}");
        }
    }

    #[test]
    fn the_acts_are_told_from_the_first_picture_on() {
        let begun = [(0.0, "standing"), (2.0, "idle_stretch"), (8.2, "idle_peace")].map(|(t, n)| (t, n.to_string()));
        assert_eq!(acts_tsv(&begun, 0.0), "0.00\tstanding\n2.00\tidle_stretch\n8.20\tidle_peace\n");
        // (a film from 5 s on: the gesture under way is there from its start)
        assert_eq!(acts_tsv(&begun, 5.0), "0.00\tidle_stretch\n3.20\tidle_peace\n");
        assert_eq!(acts_tsv(&[], 5.0), "");
    }
}
