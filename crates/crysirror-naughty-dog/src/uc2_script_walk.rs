//! BCAS20097 14555C submits the original positional ScriptMove command.
//! This is not the 139788 turn order or either sequel's controller.
use glam::Vec3;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Order {
    pub(crate) id: u64,
    pub(crate) actor_generation: u64,
    pub(crate) target: Vec3,
    pub(crate) keep_speed: bool,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Sample {
    pub(crate) target: Vec3,
    pub(crate) cap: f32,
    pub(crate) running: bool,
}

impl Order {
    /// 646D30 reads live root XYZ, not just distance on the floor.
    /// Fallback at >1500 game ticks is an actor-transform path, not
    /// permission to issue the completion receipt on timeout.
    pub(crate) fn arrived(self, root: [f32; 3]) -> bool {
        self.target.distance(root.into()) < 0.5
    }

    /// 647718 (+32=0) returns 4 with +33 set. Otherwise
    /// 647878..6478A4 blend 1.5->4 across distances 1->3.
    /// 646EB0 selects the low-speed gait only strictly below 2.5.
    pub(crate) fn sample(self, root: [f32; 3]) -> Option<Sample> {
        let distance = self.target.distance(root.into());
        if !distance.is_finite() || distance < 0.5 {
            return None;
        }
        let blend = ((distance - 1.) * 0.5).clamp(0., 1.);
        let cap = if self.keep_speed { 4. } else { (1. - blend).mul_add(1.5, blend * 4.) };
        Some(Sample {target:self.target,cap,running:cap>=2.5})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn uc2_script_walk_keeps_distance_variable_speed_and_strict_3d_receipt() {
        let normal=Order{id:6,actor_generation:4,target:Vec3::ZERO,keep_speed:false};
        let fast=Order{keep_speed:true,..normal};
        for (distance, cap, running) in [(0.5,1.5,false),(1.,1.5,false),(1.5,2.125,false),
            (2.,2.75,true),(3.,4.,true),(7.,4.,true)] {
            let at=[distance,0.,0.];
            let sample=normal.sample(at).unwrap();
            assert_eq!((sample.cap,sample.running),(cap,running));
            assert_eq!((fast.sample(at).unwrap().cap,fast.sample(at).unwrap().running),(4.,true));
        }
        let equal = [0.,0.5,0.];
        let inside = [0.,f32::from_bits(0.5f32.to_bits()-1),0.];
        let outside = [0.,f32::from_bits(0.5f32.to_bits()+1),0.];
        assert!(normal.arrived(inside));
        assert!(!normal.arrived(equal));
        assert!(!normal.arrived(outside));
        assert!(normal.sample(inside).is_none());
        assert!(normal.sample([0.,f32::NAN,0.]).is_none());
    }
}
