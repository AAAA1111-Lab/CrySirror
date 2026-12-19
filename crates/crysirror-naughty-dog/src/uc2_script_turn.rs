//! The original BCAS20097 primary actor's turn-only ScriptMove receipt.
//! 139788 -> 5794C0 queues a position; 646F18 derives the planar target
//! direction from the live actor, and 646C54 is the successful terminal.
use crate::dc::sid;
use glam::{Vec2, Vec3};

pub(crate) const STATES: [&str; 6] = [
    "idle-turn-fr", "idle-turn-fl", "idle-turn-r",
    "idle-turn-l", "idle-turn-br", "idle-turn-bl",
];

#[derive(Clone, Copy, Debug)]
pub(crate) struct Order {
    pub(crate) id: u64,
    pub(crate) primary_generation: u64,
    pub(crate) target: Vec3,
}

impl Order {
    pub(crate) fn direction(self, actor: Vec3) -> Option<Vec2> {
        let delta = self.target - actor;
        let planar=Vec2::new(delta.x,delta.z);
        let len2=planar.length_squared();
        (len2.is_finite() && len2 > f32::from_bits(0x0da2_4260))
            .then(|| planar / len2.sqrt())
    }
    pub(crate) fn can_release(self, actor: Vec3, yaw: f32, state: u32) -> bool {
        state == sid("idle") && self.direction(actor).is_some_and(|target| {
            target.dot(Vec2::new(yaw.sin(), yaw.cos())) > f32::from_bits(0x3f733333)
        })
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Motion {
    pub(crate) ticket: u64,
    pub(crate) state: u32,
    start_yaw: f32,
    arc: f32,
}

impl Motion {
    /// BCAS20097 641988 -> 63F1E0 -> 63E2F8 -> 63DF90 on
    /// the verified neutral ordinary branch. 2B360 supplies actor +X.
    /// The alternate 527BFC stance and non-neutral predecessor rules
    /// are not a general physical-stick turn replay.
    pub(crate) fn start(ticket: u64, start_yaw: f32, target: Vec2) -> Option<Self> {
        if !start_yaw.is_finite() || !target.is_finite() { return None; }
        let (x,z) = start_yaw.sin_cos();
        let angle = target.dot(Vec2::new(x,z)).clamp(-1.,1.).acos();
        let degrees = angle * f32::from_bits(0x42652ee1);
        if degrees <= 15. { return None; }
        let right_dot = target.dot(Vec2::new(z,-x));
        let left_leaf = if degrees < 135. { right_dot > 0. } else { right_dot >= 0. };
        let state = match (degrees < 60., degrees < 135., left_leaf) {
            (true, _, true) => "idle-turn-fl",
            (true, _, false) => "idle-turn-fr",
            (false, true, true) => "idle-turn-l",
            (false, true, false) => "idle-turn-r",
            (_, _, true) => "idle-turn-bl",
            (_, _, false) => "idle-turn-br",
        };
        let arc = if right_dot < 0. { -angle } else { angle };
        Some(Self { ticket, state: sid(state), start_yaw, arc })
    }

    /// 640C14 loads the stock node phase; 641794..6417AC clamps
    /// twice this phase and 641884 applies it to the target arc.
    /// Use the initial +288 orientation, not the previous host yaw.
    pub(crate) fn yaw(self, phase: f32) -> f32 {
        self.start_yaw + self.arc * (2. * phase).clamp(0., 1.)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_turn_uses_three_stock_angle_bands_and_the_node_phase() {
        for (heading, state) in [
            (16., "idle-turn-fl"),(-45., "idle-turn-fr"),
            (90., "idle-turn-l"),(-120., "idle-turn-r"),
            (155., "idle-turn-bl"),(-170., "idle-turn-br"),
        ] {
            let yaw = f32::to_radians(heading);
            let motion=Motion::start(7,0.,Vec2::new(yaw.sin(),yaw.cos())).unwrap();
            assert_eq!(motion.state,sid(state));
            assert_eq!(motion.yaw(0.),0.);
            assert!((motion.yaw(0.25)-yaw*0.5).abs()<1e-6);
            assert!((motion.yaw(0.5)-yaw).abs()<1e-6);
            assert!((motion.yaw(0.95)-yaw).abs()<1e-6);
        }
        let yaw=10_f32.to_radians();
        assert!(Motion::start(7,0.,Vec2::new(yaw.sin(),yaw.cos())).is_none());
    }

    #[test]
    fn native_turn_receipt_requires_planar_alignment_and_the_exact_idle_state() {
        let order = Order { id: 1, primary_generation: 2, target: Vec3::new(0., 400., 8.) };
        assert!(order.can_release(Vec3::ZERO, 0., sid("idle")));
        assert!(!order.can_release(Vec3::ZERO, 0., sid("run-idle")));
        assert!(!order.can_release(Vec3::ZERO, 0., sid("idle-turn-r")));
        assert!(!order.can_release(Vec3::ZERO, 1_f32, sid("idle")));
        assert!(!order.can_release(Vec3::new(0., 0., 8.), 0., sid("idle")));
        assert!(!order.can_release(Vec3::ZERO, 19_f32.to_radians(), sid("idle")));
        assert!(order.can_release(Vec3::ZERO, 18_f32.to_radians(), sid("idle")));
    }
}
