//! The cameras of `OMSI_FOOT_DEMO`: the game's own that go with the walker, one on a tripod, and
//! one fixed in the player's bus.

use crate::on_foot::camera::{Body, Follow, Obstacles, Placed};
use glam::{DVec2, DVec3, Vec3};
use omsi_sim::VehicleInstance;

/// How quickly the camera on the tripod is turned after her (1/s), and how far (m) she gets away
/// from the middle of its picture at most.
const PAN: f64 = 9.0;
const PAN_BEHIND: f64 = 0.4;
/// How much of the eyes' height is the middle of the body.
const MIDDLE: f64 = 0.62;

enum Kind {
    /// Goes with her as the game's F3 camera does and looks so far to the right of the way she
    /// faces (degrees; 180: into her face, 90: from her left), up or down.
    Follow { round: f64, pitch: f32, front: bool, follow: Follow, yaw: Option<f32>, aim: Option<Aim> },
    /// Stands `ahead` and `aside` of where she starts, `height` over the ground, and looks after
    /// her.
    Tripod { ahead: f64, aside: f64, height: f64, aim: Option<f64>, stands: Option<DVec3>, sees: Option<DVec3> },
    /// Fixed in the bus, the numbers of `OMSI_CAM_VEHICLE`.
    Bus { at: Vec3, yaw: f32, pitch: f32 },
}

/// The height over the feet (m) a camera that goes with her looks at, and the share of the eyes'
/// height it would look at of itself from as far off.
#[derive(Clone, Copy)]
struct Aim {
    height: f64,
    share: f64,
}

/// One of the cameras.
pub(super) struct Shot {
    pub name: String,
    pub fov: f32,
    kind: Kind,
    pub placed: Placed,
}

/// What the cameras are placed by.
pub(super) struct Seen<'a> {
    /// Her as drawn, and the way she faces (degrees).
    pub body: Body,
    pub heading: f64,
    /// Where she stood when the film began, and faced.
    pub start: (DVec3, f64),
    pub obstacles: &'a Obstacles<'a>,
    pub bus: Option<&'a VehicleInstance>,
    /// The ground's height near a place.
    pub ground: &'a dyn Fn(DVec3) -> f64,
}

/// `<name>:<number>:…`, at least `least` numbers and at most `N`.
fn numbers<const N: usize>(spec: &str, least: usize) -> Option<(String, [Option<f32>; N])> {
    let (name, rest) = spec.split_once(':')?;
    // (it is a folder's name)
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
        return None;
    }
    let given: Vec<f32> = rest.split(':').map(|n| n.trim().parse().ok().filter(|v: &f32| v.is_finite())).collect::<Option<_>>()?;
    (least..=N).contains(&given.len()).then(|| (name.to_string(), std::array::from_fn(|k| given.get(k).copied())))
}

impl Shot {
    /// The camera a word asks for: a name (the first two as F2 and F3 have them), or one of
    /// `cam=<name>:<round>:<pitch>:<far>:<fov>[:<height>]`,
    /// `tripod=<name>:<ahead>:<aside>:<height>:<fov>[:<height looked at>]`,
    /// `buscam=<name>:<x>:<y>:<z>:<yaw>:<pitch>[:<fov>]`.
    pub fn of(word: &str) -> Option<Shot> {
        let shot = |name: &str, fov: f32, kind| Shot { name: name.into(), fov: fov.clamp(3.0, 120.0), kind, placed: Placed::default() };
        let follow = |name: &str, round: f64, pitch: f32, front: bool, far: Option<f32>, fov: f32, aim: Option<Aim>| shot(name, fov, Kind::Follow { round, pitch, front, follow: Follow::in_place(front, pitch, far), yaw: None, aim });
        match word.split_once('=') {
            None => match word {
                "behind" => Some(follow(word, 0.0, -9.0, false, None, 60.0, None)),
                "front" => Some(follow(word, 180.0, -3.0, true, None, 60.0, None)),
                "side" => Some(follow(word, 90.0, -5.0, false, Some(3.0), 50.0, None)),
                "face" => Some(follow(word, 172.0, 2.0, true, Some(0.7), 45.0, None)),
                _ => None,
            },
            Some(("cam", spec)) => {
                let (name, [round, pitch, far, fov, height]) = numbers::<5>(spec, 4)?;
                let far = far?.clamp(0.4, 60.0);
                Some(follow(&name, round? as f64, pitch?.clamp(-80.0, 60.0), true, Some(far), fov?, height.map(|h| Aim::at(h as f64, far))))
            }
            Some(("tripod", spec)) => {
                let (name, [ahead, aside, height, fov, aim]) = numbers::<5>(spec, 4)?;
                Some(shot(&name, fov?, Kind::Tripod { ahead: ahead? as f64, aside: aside? as f64, height: height? as f64, aim: aim.map(|h| h as f64), stands: None, sees: None }))
            }
            Some(("buscam", spec)) => {
                let (name, [x, y, z, yaw, pitch, fov]) = numbers::<6>(spec, 5)?;
                Some(shot(&name, fov.unwrap_or(50.0), Kind::Bus { at: Vec3::new(x?, y?, z?), yaw: yaw?, pitch: pitch? }))
            }
            _ => None,
        }
    }

    /// How near things may be to be in its picture (m).
    pub fn near(&self) -> f32 {
        if matches!(self.kind, Kind::Bus { .. }) { 0.02 } else { 0.1 }
    }

    /// Put where it belongs for the picture of this moment, `dt` after the last.
    pub fn place(&mut self, on: &Seen, dt: f32) {
        match &mut self.kind {
            Kind::Follow { round, pitch, front, follow, yaw, aim } => {
                // (round with them, as a hand on the mouse would turn it)
                let want = on.heading + *round;
                let y = yaw.map_or(want, |y| {
                    let off = (want - y as f64 + 180.0).rem_euclid(360.0) - 180.0;
                    y as f64 + off * (1.0 - (-dt as f64 * 2.5).exp())
                });
                *yaw = Some(y.rem_euclid(360.0) as f32);
                let body = aim.map_or(on.body, |a| Body { eyes: a.height / a.share, ..on.body });
                self.placed = follow.place(*front, y as f32, *pitch, &body, on.obstacles, dt);
            }
            Kind::Tripod { ahead, aside, height, aim, stands, sees } => {
                let at = *stands.get_or_insert_with(|| {
                    let (feet, h) = (on.start.0, on.start.1.to_radians());
                    let way = DVec2::new(h.sin(), h.cos()) * *ahead + DVec2::new(h.cos(), -h.sin()) * *aside;
                    let foot = feet + way.extend(0.0);
                    foot.with_z((on.ground)(foot) + *height)
                });
                let middle = on.body.feet + DVec3::Z * aim.unwrap_or(on.body.eyes * MIDDLE);
                let see = sees.map_or(middle, |was| middle + ((was - middle) * (-dt as f64 * PAN).exp()).clamp_length_max(PAN_BEHIND));
                *sees = Some(see);
                let d = see - at;
                self.placed = Placed { at, yaw: d.x.atan2(d.y).to_degrees() as f32, pitch: d.z.atan2(d.truncate().length()).to_degrees() as f32 };
            }
            Kind::Bus { at, yaw, pitch } => {
                if let Some(v) = on.bus {
                    self.placed = Placed { at: v.position + v.body_rotation().transform_point3(*at).as_dvec3(), yaw: v.heading as f32 + *yaw, pitch: *pitch };
                }
            }
        }
    }
}

impl Aim {
    /// At `height` over the feet from `far` off (asked of the camera itself: a body as high as 1).
    fn at(height: f64, far: f32) -> Aim {
        let one = Body { feet: DVec3::ZERO, eyes: 1.0, aboard: None };
        let share = Follow::in_place(true, 0.0, Some(far)).place(true, 0.0, 0.0, &one, &Obstacles { world: None, boxes: &[], inside: None }, 0.0).at.z;
        Aim { height, share: share.max(0.1) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;

    fn after(shot: &mut Shot, feet: DVec3, heading: f64, secs: f32) -> Placed {
        let start = (DVec3::new(10.0, 20.0, 5.0), 0.0);
        for _ in 0..(secs / DT) as usize {
            let on = Seen { body: Body { feet, eyes: 1.5, aboard: None }, heading, start, obstacles: &Obstacles { world: None, boxes: &[], inside: None }, bus: None, ground: &|_| 5.0 };
            shot.place(&on, DT);
        }
        shot.placed
    }

    /// Where the picture of `shot` has a point `up` over the feet: 1 its upper edge, -1 the lower.
    fn seen_at(shot: &Shot, feet: DVec3, up: f64) -> f64 {
        let d = feet + DVec3::Z * up - shot.placed.at;
        let off = d.z.atan2(d.truncate().length()).to_degrees() - shot.placed.pitch as f64;
        off.to_radians().tan() / (shot.fov as f64 * 0.5).to_radians().tan()
    }

    #[test]
    fn only_whole_words_are_cameras() {
        for w in ["behind", "front", "side", "face", "cam=whole:160:-6:3.4:45", "cam=low:160:-6:3.4:45:0.8", "tripod=run:4:3:1.2:40", "buscam=cab:0.6:5.4:2:250:-14", "buscam=cab:0.6:5.4:2.0:250:-14:70"] {
            assert!(Shot::of(w).is_some(), "{w}");
        }
        for w in ["back", "cam=whole", "cam=whole:160:-6:3.4", "cam=whole:160:-6:3.4:x", "cam=../a:160:-6:3.4:45", "cam=:160:-6:3.4:45", "tripod=a:1:2:3:4:5:6", "buscam=cab:1:2:3:4", "camera=a:1:2:3:4"] {
            assert!(Shot::of(w).is_none(), "{w}");
        }
        assert_eq!(Shot::of("cam=whole:160:-6:3.4:45").unwrap().name, "whole");
    }

    #[test]
    fn the_whole_figure_is_in_a_picture_from_far_enough() {
        let feet = DVec3::new(10.0, 20.0, 5.0);
        let mut s = Shot::of("cam=whole:180:-6:3.4:45").unwrap();
        let p = after(&mut s, feet, 0.0, 2.0);
        // (she faces north: the camera north of her, looking south)
        assert!((p.at.y - 23.4).abs() < 0.1 && (p.yaw - 180.0).abs() < 0.5, "{p:?}");
        assert!(seen_at(&s, feet, 0.0) > -0.98 && seen_at(&s, feet, 1.95) < 0.98);
        // and one told to look at the middle of her does
        let mut s = Shot::of("cam=whole:180:0:3.4:45:0.9").unwrap();
        after(&mut s, feet, 0.0, 2.0);
        assert!(seen_at(&s, feet, 0.9).abs() < 0.01, "{:?}", s.placed);
    }

    #[test]
    fn the_tripod_stays_and_looks_after_her() {
        let mut s = Shot::of("tripod=t:4:3:1.2:40").unwrap();
        let p = after(&mut s, DVec3::new(10.0, 20.0, 5.0), 0.0, 0.5);
        assert!((p.at - DVec3::new(13.0, 24.0, 6.2)).length() < 1e-6, "{p:?}");
        assert!((p.yaw - (-3f32).atan2(-4.0).to_degrees()).abs() < 0.1);
        // she runs past and turns: the camera does not move, she is in the middle of its picture
        let feet = DVec3::new(10.0, 32.0, 5.0);
        let q = after(&mut s, feet, 90.0, 1.0);
        assert_eq!(p.at, q.at);
        assert!((q.yaw - (-3f32).atan2(8.0).to_degrees()).abs() < 0.1 && seen_at(&s, feet, 0.93).abs() < 0.01);
    }
}
