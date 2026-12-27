//! The retained PC24 math above, operating directly on the live typed body.
//! No vehicle memory, frame or actor handles are manufactured here.
#![forbid(unsafe_code)]

use super::*;
use crate::actor_world::BaseActorState;
use crate::ph_thing_state::PhThingState;

type Vector = [f32; 3];
type Math<T> = Result<T, &'static str>;

/// The four fields that MoveBox can restore before the first approaching
/// contact. The predicted centre and gravity-adjusted velocity survive.
pub(crate) struct BoxPose {
    origin: Vector,
    forward: Vector,
    right: Vector,
    up: Vector,
}

impl BoxPose {
    pub(crate) fn save(base: &BaseActorState, body: &PhThingState) -> Self {
        Self {
            origin: base.pos(),
            forward: base.dir(),
            right: body.dir_x,
            up: body.dir_y,
        }
    }

    pub(crate) fn restore(self, base: &mut BaseActorState, body: &mut PhThingState) {
        base.set_pos(self.origin);
        body.dir_y = self.up;
        base.set_dir(self.forward);
        body.dir_x = self.right;
    }
}

/// The two separation tests have different dot-product associations on PC.
pub(crate) struct BoxContact {
    pub(crate) point: Vector,
    pub(crate) normal: Vector,
    pub(crate) hit: Vector,
}

impl BoxContact {
    pub(crate) fn penetrates(&self, distance: &mut f32) -> Math<bool> {
        let surface = dot(self.hit, self.normal, [2, 1, 0])?;
        let projected = dot(self.point, self.normal, [2, 1, 0])?.store()?;
        let separation = n(projected)?.sub(surface)?;
        *distance = separation.store()?;
        Ok(separation.value() <= 0.0)
    }

    pub(crate) fn correct(
        &self,
        moved: Vector,
        stored: &mut f32,
        push: Option<&mut Vector>,
    ) -> Math<()> {
        let distance =
            dot(moved, self.normal, [2, 1, 0])?.sub(dot(self.hit, self.normal, [1, 2, 0])?)?;
        *stored = distance.store()?;
        if distance.value() <= 0.0 {
            let candidate = scale(self.normal, distance.neg())?;
            let Some(push) = push else { return Ok(()) };
            if ph_thing_norm_squared(*push, [0, 2, 1])?
                < ph_thing_norm_squared(candidate, [2, 1, 0])?
            {
                *push = candidate;
            }
        }
        Ok(())
    }
}

impl PhThingState {
    pub(crate) fn gravity_step(&mut self, dt: f32) -> Math<()> {
        let ratio = n(dt)?.div(n(self.weight)?)?;
        let acceleration = scale(self.gravity_force, ratio)?;
        self.velocity = plus(self.velocity, acceleration)?;
        Ok(())
    }

    // mafia-re 2a0d9f5 game/actors/C_PhThings.cpp:689-729, checked against
    // REA ev_67e426fd0b249fb67588676a3c353b12542261f6e6ec1a9fb0e988429a4a04df.
    // The owning caller performs SetPos and SetDir1 immediately afterwards.
    pub(crate) fn move_box_pose(&mut self, base: &mut BaseActorState, dt: f32) -> Math<()> {
        let displacement = scale(self.velocity, n(dt)?)?;
        let local = transform_assign(self.inv_rot_matrix, scale(self.rot_velocity, n(dt)?)?)?;
        let turn = motion_rotation([self.dir_x, self.dir_y, base.dir()], local)?;
        base.set_dir(transform_assign(turn, base.dir())?);
        self.dir_y = transform_assign(turn, self.dir_y)?;
        if self.has_center_offset != 0 {
            let mut from = SMatrix::identity();
            from.elements[12..15].copy_from_slice(&self.center.map(|x| -x));
            let mut to = SMatrix::identity();
            to.elements[12..15].copy_from_slice(&self.center);
            let around = matrix_product(matrix_product(from, turn)?, to)?;
            base.set_pos(transform_assign(around, base.pos())?);
        }
        self.dir_x = cross(self.dir_y, base.dir())?;
        self.dir_y = cross(base.dir(), self.dir_x)?;
        self.dir_x = normalized(self.dir_x)?;
        self.dir_y = normalized(self.dir_y)?;
        base.set_dir(normalized(base.dir())?);
        base.set_pos(plus(base.pos(), displacement)?);
        Ok(())
    }

    pub(crate) fn box_ray(
        &self,
        old_center: Vector,
        point: Vector,
        all: bool,
    ) -> Math<Option<Vector>> {
        let arm = minus(point, old_center)?;
        if dot(arm, self.velocity, [0, 2, 1])?.value() <= 0.0 && !all {
            return Ok(None);
        }
        crate::ph_thing_ai::extended_corner_delta::<()>(arm)
            .map(Some)
            .map_err(|_| "MoveBox contact ray outside numeric domain")
    }

    fn angular_response(&self, moment: Vector) -> Math<Vector> {
        let mut local = transform_assign(self.inv_rot_matrix, moment)?;
        for (lane, inverse) in local.iter_mut().zip(self.inv_inertia) {
            *lane = n(*lane)?.mul(n(inverse)?)?.store()?;
        }
        transform_assign(self.rot_matrix, local)
    }

    pub(crate) fn add_box_impulse(&mut self, point: Vector, impulse: Vector) -> Math<()> {
        let arm = minus(point, self.center)?;
        let inverse = n(1.0)?.div(n(self.weight)?)?;
        self.velocity = plus(self.velocity, scale(impulse, inverse)?)?;
        let delta = self.angular_response(cross(arm, impulse)?)?;
        self.rot_velocity = minus(self.rot_velocity, delta)?;
        Ok(())
    }

    fn contact_velocity(&self, point: Vector) -> Math<Vector> {
        minus(
            self.velocity,
            cross(self.rot_velocity, minus(point, self.center)?)?,
        )
    }

    pub(crate) fn approaching(&self, contact: &BoxContact) -> Math<bool> {
        let relative = self.contact_velocity(contact.point)?;
        Ok(dot(relative, contact.normal, [2, 1, 0])?.value() < 0.0)
    }

    // mafia-re 2a0d9f5 game/actors/C_PhThings.cpp:736-784, checked against
    // REA ev_26db0c461c6006469d04b5ea174152787110193f8d47f2d60e72e01cba7f316e.
    // The collision worker retests the approach in a different order and
    // computes friction from the pre-impulse relative velocity.
    pub(crate) fn respond_to_box_contact(
        &mut self,
        contact: &BoxContact,
        index: usize,
    ) -> Math<()> {
        let normal = contact.normal;
        let arm = minus(contact.point, self.center)?;
        let relative = self.contact_velocity(contact.point)?;
        let inertia = self.angular_response(cross(arm, normal)?)?;
        let approach = dot(relative, normal, [1, 2, 0])?;
        if approach.value() >= 0.0 {
            return Ok(());
        }
        let numerator = n(self.bounce)?.neg().mul(approach)?.store()?;
        let inverse = n(1.0)?.div(n(self.weight)?)?.store()?;
        let mut denominator = dot(cross(inertia, arm)?, normal, [1, 2, 0])?.add(n(inverse)?)?;
        if denominator.abs().value() < f64::from(1e-6f32) {
            denominator = n(1e-6)?;
        }
        let impulse = scale(normal, n(numerator)?.div(denominator)?)?;
        self.add_box_impulse(contact.point, impulse)?;
        let magnitude = vector_length(impulse)?;
        if magnitude > self.hit_impulse {
            self.hit_impulse = magnitude;
            self.hit_index = index as u16;
            self.hit_point = contact.point;
        }
        let tangent = normalized(cross(cross(normalized(relative)?, normal)?, normal)?)?;
        let sliding = crate::native_transform::try_ph_thing_friction_products(
            relative,
            normal,
            magnitude,
            self.friction,
            self.gravity,
            self.weight,
            tangent,
        )
        .map_err(|_| "MoveBox friction outside numeric domain")?;
        self.velocity = plus(self.velocity, scale(sliding, n(inverse)?)?)?;
        self.rot_velocity = plus(
            self.rot_velocity,
            self.angular_response(cross(sliding, arm)?)?,
        )?;
        Ok(())
    }
}
