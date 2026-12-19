// SPDX-License-Identifier: MPL-2.0
//! Original BCAS20024 stock proximity and VMX heading sector.
/// `287CF4..287F80` and alternate `2886E4..288950`: classify the
/// stock ahead sector before querying the raw planar/height range.
/// The two dot products consume the oriented **biased** planar
/// vector; the Y range later uses the untouched item-minus-actor.
pub(super) fn inside_stock_ahead_sector(
    actor: [f32;3], item:[f32;3], orientation:[f32;4],
) -> Option<bool> {
    if actor.iter().chain(item.iter()).chain(orientation.iter()).any(|v| !v.is_finite()) {
        return None;
    }
    let [x,y,z,w]=orientation;
    if (x.mul_add(x,y.mul_add(y,z.mul_add(z,w*w)))-1.).abs()>2e-5 {return None;}
    let xx_zz=x.mul_add(x,z*z);
    let xx_yy=x.mul_add(x,y*y);
    let zz_yy=z.mul_add(z,y*y);
    let right_y=2.0*x.mul_add(y,z*w);
    let forward_x=2.0*z.mul_add(x,y*w);
    let forward_z=xx_yy.mul_add(-2.,1.);
    let right_x=zz_yy.mul_add(-2.,1.);
    let right_z=2.0*x.mul_add(z,-(y*w));
    // 287DD0..E2C writes X/Y/Z in that literal order: right.y,
    // forward.y, up.y. The used X/Z alone retain the same operation.
    let shift=0.7_f32;
    let delta_x=right_y.mul_add(shift,0.)+item[0]-actor[0];
    let delta_z=xx_zz.mul_add(-2.,1.).mul_add(shift,0.)+item[2]-actor[2];
    let dot_forward=delta_x.mul_add(forward_x,0.) + delta_z.mul_add(forward_z,0.);
    if dot_forward<=0. {return Some(false);}
    let dot_right=delta_x.mul_add(right_x,0.) + delta_z.mul_add(right_z,0.);
    Some(dot_forward>dot_right.abs())
}

/// 289338 resolves the same live OldPlayer from 10616D28, reads
/// character +A0 → PlayerCollision +80 → requested velocity +10,
/// and computes XZ magnitude without subtracting another position.
/// Outside the ahead sector, distance must also be less than speed.
/// The unconditional native extent is 1.4 + speed/9.
pub(super) fn passes_stock_proximity(
    raw_xz:f32,raw_dy:f32,ahead:bool,native_planar_speed:Option<f32>
)->Option<bool> {
    // Sufficient for all finite nonnegative original speed receipts.
    // No unknown body speed is read or replaced for any other branch.
    if native_planar_speed.is_some_and(|speed| !speed.is_finite() || speed<0.) {return None;}
    if ahead && inside_ordinary_bounds(raw_xz,raw_dy) && raw_xz<1.4 {
        return Some(true);
    }
    let speed=native_planar_speed?;
    if !raw_xz.is_finite() || !raw_dy.is_finite() || !speed.is_finite() || speed<0. {return None;}
    Some(inside_ordinary_bounds(raw_xz,raw_dy) &&
        (ahead || raw_xz<speed) && raw_xz<(1./9.0_f32).mul_add(speed,1.4))
}

/// Geometry bounds actually consumed by ordinary scan (288030..288094).
/// The PPU compares all three boundaries strictly, not a host sphere.
pub(super) fn inside_ordinary_bounds(native_distance_xz:f32, item_minus_actor_y:f32)->bool {
    native_distance_xz >= 0. && native_distance_xz < 2.
        && item_minus_actor_y > f32::from_bits(0xbf4c_cccd)
        && item_minus_actor_y < 1.5
}
