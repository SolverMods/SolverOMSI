//! What a driver figure reads of the vehicle it sits in: the player's bus is read in place,
//! a timetable bus through its copy in the traffic's snapshot (`DriverFrame`), so that the
//! traffic's simulation is not read while its drivers are posed.

use glam::{DVec3, Mat4};
use omsi_sim::view_events::{DriverFrame, FrameSnapshot};
use omsi_sim::{VehicleInstance, VehicleType};
use std::sync::Arc;

/// The vehicle a [`super::DriverFigure`] sits in.
pub trait DriverCar {
    fn ty(&self) -> &VehicleType;
    fn position(&self) -> DVec3;
    /// The body's rotation (heading, pitch and roll).
    fn body_rotation(&self) -> Mat4;
    fn var(&self, name: &str) -> Option<f32>;
    /// The transform of mesh `i` in the vehicle's frame (`VehicleInstance::mesh_transforms`).
    fn mesh_transform(&self, i: usize) -> Option<Mat4>;
    /// The factor animation `anim` of mesh `i` turns by now, when it is not the model's (the
    /// player's cab wheel scaled by `cab_wheel_rotation`).
    fn anim_factor(&self, _i: usize, _anim: usize) -> Option<f32> {
        None
    }
    /// How far the sprung driver's seat stands above its rest (m): the figure sitting on it
    /// rides up and down with it, as its mesh does (`VehicleInstance::driver_seat_travel`).
    fn seat_travel(&self) -> f32 {
        0.0
    }
    /// The driver's seat: the vehicle's first `[drivpos]`.
    fn driver_seat(&self) -> Option<omsi_vehicle::cabin::PassPos> {
        super::cabin_of(&self.ty().def)?
            .driver_positions
            .first()
            .cloned()
    }

    // --- what only a character (`omsi_sim::human::character`) asks for

    /// The type to keep: her cab is read from it, on another thread if need be.
    fn shared_ty(&self) -> Arc<VehicleType>;
    /// Whether mesh `i` is drawn now, and its material slot `slot` not faded out.
    fn drawn(&self, _i: usize, _slot: Option<usize>) -> bool {
        true
    }
    /// The meshes' transforms with every variable `moves` names (a door's) at `value`, where
    /// the vehicle can say.
    fn transforms_with(&self, _moves: &dyn Fn(&str) -> bool, _value: f32) -> Option<Vec<Mat4>> {
        None
    }
    /// How many crashes it has had and the energy (J) of the last.
    fn crashes(&self) -> (u32, f32) {
        (0, 0.0)
    }
    /// How far the road wheels turn each way (radians), where it is known.
    fn lock(&self) -> Option<f32> {
        None
    }
    /// The sun over the horizon (degrees) and the hour of the day, where they are known.
    fn sky(&self) -> Option<(f32, f32)> {
        None
    }
}

impl DriverCar for VehicleInstance {
    fn ty(&self) -> &VehicleType {
        &self.ty
    }

    fn position(&self) -> DVec3 {
        self.position
    }

    fn body_rotation(&self) -> Mat4 {
        VehicleInstance::body_rotation(self)
    }

    fn var(&self, name: &str) -> Option<f32> {
        VehicleInstance::var(self, name)
    }

    fn mesh_transform(&self, i: usize) -> Option<Mat4> {
        self.mesh_transforms.get(i).copied()
    }

    fn anim_factor(&self, i: usize, anim: usize) -> Option<f32> {
        self.animators.get(i)?.anims.get(anim).map(|a| a.0.factor)
    }

    fn shared_ty(&self) -> Arc<VehicleType> {
        self.ty.clone()
    }

    fn drawn(&self, i: usize, slot: Option<usize>) -> bool {
        self.mesh_props.get(i).is_none_or(|p| {
            p.visible && slot.is_none_or(|s| p.slot_alpha.get(s).is_none_or(|a| *a > 0.01))
        })
    }

    fn transforms_with(&self, moves: &dyn Fn(&str) -> bool, value: f32) -> Option<Vec<Mat4>> {
        let mut animators = self.animators.clone();
        for a in &mut animators {
            for (def, _, state) in a.anims.iter_mut() {
                let to = if moves(&def.variable) {
                    value * def.factor + def.offset
                } else {
                    state.value
                };
                // (as it stands, whatever its variable says now)
                (state.var, state.value, state.initialized) = (None, to, true);
                (def.factor, def.offset, def.delay, def.max_speed) = (0.0, to, 0.0, 0.0);
            }
        }
        let mut all: Vec<Mat4> = animators.iter_mut().map(|a| a.update(0.0, &[])).collect();
        omsi_sim::anim::apply_parents(&animators, &mut all);
        Some(all)
    }

    fn crashes(&self) -> (u32, f32) {
        (self.crashes, self.last_impact)
    }

    fn lock(&self) -> Option<f32> {
        Some(self.physics.max_steer_deg.to_radians()).filter(|l| l.is_finite() && *l > 0.1)
    }

    fn sky(&self) -> Option<(f32, f32)> {
        Some((self.host.sun_alt, (self.host.clock.time / 3600.0) as f32))
    }

    fn seat_travel(&self) -> f32 {
        self.driver_seat_travel()
    }
}

/// A coupled part with a driver's cab of its own (the NF6D's rear cab), as the driver sitting
/// in it reads it: its body and meshes, its own variables where it runs its own scripts,
/// else the leading vehicle's.
pub struct PartCar<'a> {
    pub part: &'a omsi_sim::vehicle::TrailerPart,
    pub main: &'a VehicleInstance,
}

impl DriverCar for PartCar<'_> {
    fn ty(&self) -> &VehicleType {
        &self.part.ty
    }

    fn position(&self) -> DVec3 {
        self.part.position
    }

    fn body_rotation(&self) -> Mat4 {
        self.part.body_rotation()
    }

    fn var(&self, name: &str) -> Option<f32> {
        self.part.run_var(name).or_else(|| self.main.var(name))
    }

    fn mesh_transform(&self, i: usize) -> Option<Mat4> {
        self.part.mesh_transforms.get(i).copied()
    }

    /// The cab's seat as [`super::part_cab_seat`] finds it (the NF6D's rear cab car has no
    /// cabin of its own: the seat of its section's stand-in, where its cab is).
    fn driver_seat(&self) -> Option<omsi_vehicle::cabin::PassPos> {
        let k = self
            .main
            .trailers
            .iter()
            .position(|t| std::ptr::eq(t, self.part))?;
        super::part_cab_seat(self.main, k)
    }

    fn shared_ty(&self) -> Arc<VehicleType> {
        self.part.ty.clone()
    }

    fn drawn(&self, i: usize, slot: Option<usize>) -> bool {
        self.part.mesh_props.get(i).is_none_or(|p| {
            p.visible && slot.is_none_or(|s| p.slot_alpha.get(s).is_none_or(|a| *a > 0.01))
        })
    }

    fn crashes(&self) -> (u32, f32) {
        self.main.crashes()
    }

    fn sky(&self) -> Option<(f32, f32)> {
        self.main.sky()
    }
}

/// A timetable bus of the traffic's snapshot, as its driver reads it.
pub struct SnapshotBus<'a> {
    pub snap: &'a FrameSnapshot,
    pub bus: &'a DriverFrame,
}

impl DriverCar for SnapshotBus<'_> {
    fn ty(&self) -> &VehicleType {
        &self.bus.ty
    }

    fn position(&self) -> DVec3 {
        self.bus.position
    }

    fn body_rotation(&self) -> Mat4 {
        self.bus.rotation
    }

    fn var(&self, name: &str) -> Option<f32> {
        let i = omsi_script::compile::with_lower(name, |k| self.bus.var_index.get(k).copied())?;
        self.snap.driver_vars(self.bus).get(i as usize).copied()
    }

    fn mesh_transform(&self, i: usize) -> Option<Mat4> {
        self.snap.driver_transforms(self.bus).get(i).copied()
    }

    fn shared_ty(&self) -> Arc<VehicleType> {
        self.bus.ty.clone()
    }
}
