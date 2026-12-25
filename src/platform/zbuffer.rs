//! A depth buffer for the 3D picture. The game draws without one, back to front by its depth
//! buckets (as on the PlayStation, 0x40ca10): a ground tile whose middle was nearer than a
//! decal lying on it painted part of the decal over, models' faces came out in the wrong
//! order. Each corner's depth is known from the hooked projections (`ao::depths`, the depth
//! attachment's), so `glide` tests the 3D primitives whose corners all have one:
//!
//! - solid ones (opaque, or alpha-blended as the game draws its solid geometry) test and write,
//!   first the depth alone where their alpha is at least 0.75 (keyed holes, a lattice's gaps, translucent liquids do
//!   not hide what is behind), then the colour where they are not behind it. The depth they
//!   write lies `SLACK` farther than they are: what is drawn later within that of a surface
//!   (decals, overlapping tiles, faces on faces) is drawn in the game's order, on top; only what
//!   is farther by more is hidden (a strict test made coplanar surfaces fight, their corners'
//!   depths are rounded apart);
//! - blended and darkening ones (smoke, glows, the game's shadows) only test, nearer by more
//!   (`TEST_BIAS`), so sprites standing in the ground are not cut by it;
//! - the game's round shadows, whose rims are mostly not projected points, take the depths of
//!   the level ground through their centre (`lay_shadow`): without a test they showed through
//!   walls;
//! - corners whose depth was borrowed from the others (clipped at the near plane, sprites) only
//!   test, never write.
//!
//! The rest (the HUD, primitives without depth) is drawn in the game's order as before; a
//! batch holds one kind only (`glide`'s `batch_z`). The buffer (32-bit float, 1 - NEAR / z) is
//! a renderbuffer beside the depth attachment, with its samples, cleared with it.
//!
//! REG_DWORD `DepthBuffer` (default on; on Android only for GPUs of class Mid and up, `gpu.rs`:
//! it needs the depth attachment, which phones' drivers have been fussy about),
//! `FCOP_ZBUFFER=0/1`; in the Advanced Graphics dialog.

use super::light::Setting;

/// The projections' focal length in their units (2560x1920: 0x457340, sy = 960 - y * 4096 / z).
const FOCAL: f32 = 4096.0;
/// A round shadow is tested this share of its depth nearer than the level ground: the ground
/// itself, or a slight slope, must not cut it (walls that hide one are far nearer than that).
const SHADOW_NEARER: f32 = 0.02;

static SETTING: Setting = Setting::by_gpu("DepthBuffer", "FCOP_ZBUFFER", super::gpu::Tier::Mid);

/// Solid primitives write their depth this share of it farther (`SLACK` of the module; decals
/// lie 0.25...0.4% of their depth above the ground: 0.2% left notches in them).
/// `FCOP_ZSLACK` for tests.
pub fn slack() -> f32 {
    static S: std::sync::OnceLock<f32> = std::sync::OnceLock::new();
    *S.get_or_init(|| std::env::var("FCOP_ZSLACK").ok().and_then(|v| v.parse().ok()).unwrap_or(0.001))
}
/// Blended primitives' depth (test only) is pulled nearer by this share.
pub const TEST_BIAS: f32 = 0.004;

pub fn enabled() -> bool {
    SETTING.get()
}

/// The Advanced Graphics dialog's OK: saved, and used from the next picture on.
pub fn set_enabled(on: bool) {
    SETTING.set(on);
}

/// The depth at which the ray through `at` meets the level ground that holds the point seen at
/// `centre` with depth `zc` (both points from the view's centre in 2560x1920 units, y down).
/// `up`: the world's up in view space; `k`: widescreen's narrowing of x. A ray that does not
/// come down to the ground near there keeps `zc`.
pub fn ground_depth(up: [f32; 3], k: f32, centre: (f32, f32), zc: f32, at: (f32, f32)) -> f32 {
    // up . (the ray through the point, z = 1)
    let along = |(x, y): (f32, f32)| up[0] * x / (FOCAL * k) - up[1] * y / FOCAL + up[2];
    let ratio = along(centre) / along(at);
    if (0.5..2.0).contains(&ratio) { zc * ratio } else { zc }
}

/// A round shadow's depths (the game's fan: its centre first; points in 2560x1920 units of its
/// view): the level ground's through the centre, whose depth `z` holds first.
pub fn lay_shadow(mut points: impl Iterator<Item = (f32, f32)>, z: &mut [f32]) {
    let (Some(up), Some(&zc), Some(first)) = (super::shadows::world_up(), z.first(), points.next()) else { return };
    let cx = super::wide::centre() as f32;
    let from_centre = |(x, y): (f32, f32)| (x - cx, y - 960.0);
    let (centre, k) = (from_centre(first), super::wide::k());
    z[0] = zc * (1.0 - SHADOW_NEARER);
    for (p, z) in points.zip(&mut z[1..]) {
        *z = ground_depth(up, k, centre, zc, from_centre(p)) * (1.0 - SHADOW_NEARER);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A round shadow of the first mission, as measured: the camera 29 degrees down, its fan's
    /// centre and the rim points the game had projected (2560x1920 units from the view's
    /// centre, y down).
    #[test]
    fn a_shadows_rim_lies_on_the_ground_through_its_centre() {
        let (sin, cos) = 29f32.to_radians().sin_cos();
        let up = [0.0, cos, -sin];
        for (at, measured) in [((23.0, 654.0), 6151.0), ((-6.0, 465.0), 6575.0), ((81.0, 550.0), 6377.0)] {
            let z = ground_depth(up, 1.0, (1.0, 557.0), 6361.0, at);
            assert!((z - measured).abs() < 3.0, "{at:?}: {z}, the game has {measured}");
        }
    }

    #[test]
    fn a_point_above_the_horizon_keeps_the_centres_depth() {
        // a level camera: the ground ends at the middle of the screen
        assert_eq!(ground_depth([0.0, 1.0, 0.0], 1.0, (0.0, 500.0), 3000.0, (0.0, -100.0)), 3000.0);
    }
}
