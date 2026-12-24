//! The walker seen from outside, in the game: what stands round the head for the camera
//! (`orbit`) to keep clear of, and the camera put there.

use super::orbit::{self, Look, Stand, Surroundings, Walker};
use super::*;
use omsi_scene::camera_arm::Solids;

/// How far from the head (m) a vehicle's origin may be for one of its boxes to matter.
const VEHICLES: f64 = 45.0;
/// The room round the camera's reach in which things are looked for (m): the shoulder's way
/// aside and the skin.
const SPARE: f64 = 1.0;

/// The walls the map has within `reach` of `head` that have no triangles in `solids`: a hedge
/// or a wire fence of cut-out pictures, by the box they are solid with.
fn boxes(w: &crate::scene::World, solids: &Solids, head: DVec3, reach: f64) -> Vec<Obb> {
    let probe = Obb {
        center: head.truncate(),
        half: DVec2::splat(reach),
        heading: 0.0,
        z0: head.z - reach,
        z1: head.z + reach,
        velocity: DVec2::ZERO,
        mass: 0.0,
        pole: None,
        id: -1,
    };
    let mut found = w.data.peek().lists.collision.obstacles_near(&probe);
    found.retain(|o| orbit::hides(o) && !solids.has(o.id));
    found
}

/// Where the walker is, for what is round them.
pub(super) struct Place {
    pub head: DVec3,
    /// The height of the feet.
    pub feet: f64,
    /// In a bus or a seat of one.
    pub riding: bool,
    /// Stepping through a door: in the bus as soon as the head is.
    pub stepping: bool,
}

/// The camera's next look from outside at a walker who is at `place`. `vehicles` calls its
/// argument with every vehicle there is.
#[allow(clippy::too_many_arguments)]
pub(super) fn look(
    orbit: &mut orbit::Orbit,
    walker: &Walker,
    place: &Place,
    world: Option<&crate::scene::World>,
    vehicles: impl FnOnce(&mut dyn FnMut(&omsi_sim::VehicleInstance)),
    now: Option<Look>,
    still: bool,
    dt: f64,
) -> Look {
    let head = place.head;
    // the vehicles: the bus the walker is in is a room, the others are walls
    let (mut others, mut rooms) = (Vec::new(), Vec::new());
    vehicles(&mut |v| {
        if (v.position - head).length() > VEHICLES {
            return;
        }
        let boxes = v.train_boxes();
        if (place.riding || place.stepping) && boxes.iter().any(|o| orbit::is_in(head, o)) {
            rooms.extend(boxes);
        } else {
            others.extend(boxes);
        }
    });
    let aboard = place.riding || !rooms.is_empty();
    let reach = orbit.reach() + SPARE;
    others.retain(|o| (o.center - head.truncate()).length() < reach + o.half.length());
    let solids = match (world, aboard) {
        (Some(w), false) => {
            let solids = Solids::round(w, head, reach);
            others.extend(boxes(w, &solids, head, reach));
            solids
        }
        _ => Solids::default(),
    };
    let floor = |x: f64, y: f64, z: f64| {
        let data = world?.data.peek();
        // (nothing under it, and something over it: it is in the ground)
        data.drive_probe(x, y, z + 0.3)
            .below
            .or_else(|| data.walk_height(x, y).filter(|h| *h > z))
    };
    let around = Surroundings {
        walls: others,
        solids: &|from, dir, len, r| solids.clear(from, dir, len, r),
        rooms,
        aboard,
        feet: place.feet,
        floor: &floor,
    };
    orbit.frame(walker, now, still, dt, &around)
}

/// The camera outside the walker `f`, this frame.
pub(super) fn camera(f: &mut OnFoot, cx: &mut OnFootCx, body: Option<(DVec3, f64, DVec3)>, dt: f64) {
    let Some(cam) = cx.view.camera.as_mut() else {
        return;
    };
    let head = f.head(body);
    let (stand, height) = match (f.seat, f.inside) {
        (Some(_), _) => (Stand::Seat, 0.0),
        (None, Some((_, local))) => (Stand::Aboard, local.z as f64),
        (None, None) => (Stand::Ground, f.pos.z + f.lift),
    };
    let walker = Walker {
        head,
        stand,
        height,
        vz: f.vz,
        yaw: f.yaw,
        pitch: f.pitch,
        settling: f.settle > 0.0,
    };
    let place = Place {
        head,
        feet: f.pos.z + f.lift,
        riding: stand != Stand::Ground,
        stepping: f.transit.is_some(),
    };
    let now = Look {
        at: cam.position,
        yaw: cam.yaw,
        pitch: cam.pitch,
        roll: cam.roll,
    };
    let look = look(
        &mut f.orbit,
        &walker,
        &place,
        cx.world.world.as_deref(),
        |add| {
            each_vehicle(
                cx.player.player.as_ref(),
                cx.player.placed,
                cx.traffic.traffic.as_ref(),
                &cx.net.remotes,
                add,
            )
        },
        Some(now),
        *cx.clock.paused,
        dt,
    );
    f.settle = (f.settle - dt as f32).max(0.0);
    f.lag = DVec3::ZERO;
    // (the eyes start from here when the view goes back into them)
    f.eye = Some(look.at);
    f.eye_yaw = look.yaw;
    cam.position = look.at;
    cam.yaw = look.yaw;
    cam.pitch = look.pitch;
    cam.roll = look.roll;
}
