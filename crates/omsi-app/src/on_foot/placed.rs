//! The player's figure put anywhere on the map and seen by the walker's own camera (`orbit`,
//! `third`), in a run without a window: for pictures and measurements of the camera where it
//! is hard put - against a wall, between a wall and a bus, in a shelter, aboard, on a slope.
//!
//! `J_PLACE=x,y,heading[,z]` puts the figure of `J_WALK_TEST` there (as `--spawn` a bus),
//! `J_PLACE=bus,x,y,heading,z` in the own bus's cabin (its own frame); `J_ORBIT` is then the
//! view of its camera, the yaw against the heading (0: from behind). Several places, each for
//! `J_PLACE_S` seconds (10): `place[/what it does[/view]];place...`, the second as
//! `J_WALK_TEST`, the third as `J_ORBIT`. Each frame's camera goes to the log.

use super::orbit::{Look, Orbit, Stand, Walker};
use super::third::{self, Place};
use super::*;
use omsi_scene::camera_arm::Solids;

/// Where the figure stands: the point and the heading, of the world or of the own bus.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Spot {
    Map(DVec2, f64, Option<f64>),
    Bus(glam::Vec3, f64),
}

/// The view asked for: the yaw against the figure's heading at first, the pitch, the distance
/// and how fast the view turns (degrees a second).
#[derive(Debug, Clone, Copy)]
pub(crate) struct View {
    pub yaw: f64,
    pub pitch: f64,
    pub dist: f64,
    pub turn: f64,
}

/// The figure as it is this frame.
pub(crate) struct Figure {
    pub feet: DVec3,
    /// How high it is off the ground in a jump (m), and how fast that changes (m/s).
    pub lift: f64,
    pub vz: f64,
    /// Its feet, heading and eyes as drawn (`avatar_body`).
    pub body: Option<(DVec3, f64, DVec3)>,
    pub seated: bool,
    /// The floor's height in the cabin, in a bus.
    pub aboard: Option<f64>,
}

/// One place of a run: where, what the figure does there (None: `J_WALK_TEST`), from where it is
/// seen.
#[derive(Debug, Clone)]
struct Stop {
    spot: Spot,
    does: Option<String>,
    view: View,
}

pub(crate) struct Placed {
    stops: Vec<Stop>,
    /// How long each is stayed at (s), and which one it is now.
    each: f64,
    now: usize,
    orbit: Orbit,
    look: Option<Look>,
}

impl View {
    /// `yaw,pitch,distance[,degrees a second]`.
    fn parse(spec: &str) -> Option<View> {
        let v: Vec<f64> = spec.split(',').filter_map(|s| s.trim().parse().ok()).collect();
        (v.len() >= 3).then(|| View { yaw: v[0], pitch: v[1], dist: v[2], turn: v.get(3).copied().unwrap_or(0.0) })
    }
}

impl Stop {
    fn parse(spec: &str, view: View) -> Option<Stop> {
        let mut parts = spec.split('/');
        let spot = Spot::parse(parts.next()?.trim())?;
        let does = parts.next().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        let view = match parts.next() {
            Some(v) => View::parse(v)?,
            None => view,
        };
        Some(Stop { spot, does, view })
    }
}

impl Spot {
    fn parse(spec: &str) -> Option<Spot> {
        let (bus, rest) = match spec.strip_prefix("bus,") {
            Some(rest) => (true, rest),
            None => (false, spec),
        };
        let v: Vec<f64> = rest.split(',').map(|s| s.trim().parse().ok()).collect::<Option<_>>()?;
        match (bus, v.as_slice()) {
            (false, [x, y, h]) => Some(Spot::Map(DVec2::new(*x, *y), *h, None)),
            (false, [x, y, h, z]) => Some(Spot::Map(DVec2::new(*x, *y), *h, Some(*z))),
            (true, [x, y, h, z]) => Some(Spot::Bus(glam::Vec3::new(*x as f32, *y as f32, *z as f32), *h)),
            _ => None,
        }
    }
}

impl Placed {
    /// What `J_PLACE` asks for, if anything; `view`: where `J_ORBIT` looks from.
    pub(crate) fn from_env(view: View) -> Option<Placed> {
        let spec = std::env::var("J_PLACE").ok()?;
        let mut stops = Vec::new();
        for part in spec.split(';').filter(|p| !p.trim().is_empty()) {
            match Stop::parse(part, view) {
                Some(stop) => stops.push(stop),
                None => log::warn!("J_PLACE: \"{part}\" is no x,y,heading[,z] or bus,x,y,heading,z"),
            }
        }
        let each = std::env::var("J_PLACE_S").ok().and_then(|s| s.parse().ok()).unwrap_or(10.0);
        let dist = stops.first()?.view.dist;
        Some(Placed { stops, each, now: 0, orbit: Orbit::new(dist), look: None })
    }

    /// The run at `t`: where the figure starts from, what it does there and since when.
    pub(crate) fn stop(&mut self, t: f64) -> (Spot, Option<&str>, f64) {
        let k = ((t / self.each) as usize).min(self.stops.len() - 1);
        if k != self.now {
            // (another walk: nothing is left of the camera before)
            (self.now, self.look) = (k, None);
            self.orbit = Orbit::new(self.stops[k].view.dist);
        }
        let stop = &self.stops[k];
        (stop.spot, stop.does.as_deref(), t - k as f64 * self.each)
    }

    /// The camera of this frame: its place, yaw, pitch and whether the figure is drawn.
    /// `t` is the time at this place, `heading` the figure's at its start.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn frame(
        &mut self,
        world: &crate::scene::World,
        figure: &Figure,
        heading: f64,
        t: f64,
        dt: f64,
        vehicles: impl Fn(&mut dyn FnMut(&omsi_sim::VehicleInstance)),
    ) -> (DVec3, f32, f32, bool) {
        let over = |h: f64| figure.feet + DVec3::new(0.0, 0.0, h + figure.lift);
        let head = match figure.body {
            Some((_, _, eye)) if figure.seated => eye,
            Some((feet, _, eye)) => over(eye.z - feet.z),
            None => over(1.62),
        };
        let view = self.stops[self.now].view;
        let yaw = (heading + view.yaw + view.turn * t).rem_euclid(360.0);
        let stand = match (figure.seated, figure.aboard) {
            (true, _) => Stand::Seat,
            (_, Some(_)) => Stand::Aboard,
            _ => Stand::Ground,
        };
        let walker = Walker {
            head,
            stand,
            height: figure.aboard.unwrap_or(figure.feet.z + figure.lift),
            vz: figure.vz,
            yaw: yaw as f32,
            pitch: view.pitch as f32,
            settling: false,
        };
        let place = Place {
            head,
            feet: figure.feet.z + figure.lift,
            riding: stand != Stand::Ground,
            stepping: false,
        };
        let look = third::look(&mut self.orbit, &walker, &place, Some(world), &vehicles, self.look, false, dt);
        // (measured apart from how the camera was kept clear: the nearest solid triangle, the
        // ground under it, the deepest it is in a vehicle's box)
        let solid = Solids::round(world, look.at, 2.0).gap(look.at, 2.0);
        let ground = world.data.peek().drive_probe(look.at.x, look.at.y, look.at.z + 0.3).below;
        let mut in_vehicle = false;
        vehicles(&mut |v| in_vehicle |= v.train_boxes().iter().any(|o| orbit::is_in(look.at, o)));
        log::info!(
            "walker's camera: place {} t {t:.3} yaw {yaw:.2} at {:.3} {:.3} {:.3} dist {:.3} solid {solid:.3} ground {:.3} vehicle {} shown {}",
            self.now,
            look.at.x,
            look.at.y,
            look.at.z,
            (look.at - head).length(),
            ground.map_or(9.0, |g| (look.at.z - g).min(9.0)),
            in_vehicle as u8,
            self.orbit.shown as u8,
        );
        self.look = Some(look);
        (look.at, look.yaw, look.pitch, self.orbit.shown)
    }

    /// The camera of the last frame.
    pub(crate) fn seen_from(&self) -> Option<(DVec3, f32, f32)> {
        self.look.map(|l| (l.at, l.yaw, l.pitch))
    }
}

#[test]
fn a_place_is_read_as_it_is_written() {
    let at = DVec2::new(-12.5, 40.0);
    assert_eq!(Spot::parse("-12.5,40,90"), Some(Spot::Map(at, 90.0, None)));
    assert_eq!(Spot::parse("-12.5, 40, 90, 3.5"), Some(Spot::Map(at, 90.0, Some(3.5))));
    assert_eq!(Spot::parse("bus,0,-2,180,0.35"), Some(Spot::Bus(glam::Vec3::new(0.0, -2.0, 0.35), 180.0)));
    for wrong in ["", "1,2", "1,2,x", "bus,1,2,3", "1,2,3,4,5"] {
        assert_eq!(Spot::parse(wrong), None, "{wrong}");
    }
    let view = View { yaw: 0.0, pitch: -10.0, dist: 3.2, turn: 0.0 };
    let stop = Stop::parse("1,2,90/walk,3/45,-20,4,36", view).unwrap();
    assert_eq!((stop.does.as_deref(), stop.view.dist, stop.view.turn), (Some("walk,3"), 4.0, 36.0));
    let stop = Stop::parse("1,2,90", view).unwrap();
    assert_eq!((stop.does, stop.view.pitch), (None, -10.0));
}
