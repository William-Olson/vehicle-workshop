//! The Ruiner replacement ships with raised pods on a static misc part.
//! Its numbered headlights are lower down in the bumper. Keep them fixed.
use super::PodTreatment;
use crate::convert::{
    lamps,
    mods::dominant_bones,
    popup::{add, bounds, mean, same_shape, sub, unit, Hinge, Pods, Point, Reflectors},
    signals,
};
use crate::gta6::lamp_lenses::tris;
use crate::ir::{Drawable, Geometry};
use crate::skeleton::{
    derive::{cross, m4_nd, worlds_any},
    la,
};
use crate::value::NdArray;
use std::collections::BTreeMap;

impl Hinge {
    // The game uses the mesh bind pose when the lights are off, even if
    // the first animation key says otherwise. Bake the inverse stroke.
    fn close(&self, v: [f32; 3], point: bool) -> [f32; 3] {
        let axis = self.axis.map(f64::from);
        let pivot = if point {
            self.pivot.map(f64::from)
        } else {
            [0.; 3]
        };
        let v = sub(v.map(f64::from), pivot);
        let (sin, cos) = (-f64::from(self.radians)).sin_cos();
        let along =
            (1. - cos) * la::dot3_seq(axis, v) - if point { f64::from(self.slide) } else { 0. };
        let perpendicular = cross(axis, v);
        std::array::from_fn(|k| {
            (pivot[k] + cos * v[k] + sin * perpendicular[k] + along * axis[k]) as f32
        })
    }
}

#[derive(Default)]
struct RaisedSide {
    paint: Vec<Point>,
    bulbs: Vec<Point>,
    hood: Vec<Point>,
    bumper: Vec<Point>,
}

// A static raised housing has no authored hinge. Estimate its transverse
// axis along the trailing edge of the lid and close the leading edge to
// the bumper lip. Reject flat fascias, light bars and recessed fog lamps.
fn raised_hinge(side: &RaisedSide) -> Option<Hinge> {
    let [lo, hi] = bounds(&side.paint);
    let [a, b] = bounds(&side.bulbs);
    let width = hi[0] - lo[0];
    if side.paint.len() < 12
        || side.bulbs.len() < 12
        || !(0.18..0.65).contains(&width)
        || !(0.15..0.65).contains(&(hi[1] - lo[1]))
        || !(0.055..0.25).contains(&(hi[2] - lo[2]))
        || a[0] < lo[0]
        || b[0] > hi[0]
        || a[1] < lo[1]
        || b[1] > hi[1]
        || b[0] - a[0] < width * 0.45
        || b[2] >= hi[2]
        || a[2] >= lo[2]
    {
        return None;
    }
    // Sample by distance, so extra vertices on a bevel don't bias the fit.
    let edge = |fraction: f64, direction: f64| {
        let x = lo[0] + width * fraction;
        let score = |p: &Point| direction * p[1] + 1.6 * (p[0] - x).abs();
        side.paint
            .iter()
            .copied()
            .min_by(|p, q| score(p).total_cmp(&score(q)))
    };
    let near = |p: Point, panel: &[Point]| {
        let score = |q: &Point| (p[0] - q[0]).hypot(p[1] - q[1]).hypot(0.3 * (p[2] - q[2]));
        panel
            .iter()
            .copied()
            .min_by(|u, v| score(u).total_cmp(&score(v)))
            .filter(|q| (p[0] - q[0]).hypot(p[1] - q[1]) < 0.065)
    };
    let rear = if hi[0] < 0. {
        [edge(0.05, 1.)?, edge(0.38, 1.)?, edge(0.58, 1.)?]
    } else {
        [edge(0.42, 1.)?, edge(0.62, 1.)?, edge(0.95, 1.)?]
    };
    let mut lift = 0.;
    for p in rear {
        let q = near(p, &side.hood)?;
        if (q[2] - p[2]).abs() > 0.05 {
            return None;
        }
        lift += (q[2] - p[2]) / 3.;
    }
    let [dx, dy, _] = sub(rear[2], rear[0]);
    let axis = unit([dx, dy, 0.])?;
    let back = edge(0.5, 1.)?;
    let front = edge(0.5, -1.)?;
    let sill = near(front, &side.bumper)?;
    let run = la::dot3_seq(sub(front, back), [-axis[1], axis[0], 0.]);
    let rise = front[2] - back[2];
    if axis[0] < 0.8 || run < 0.12 || rise < 0.055 || sill[2] > a[2] {
        return None;
    }
    let closed = (sill[2] - 0.004 - back[2] - lift) / run.hypot(rise);
    let radians = rise.atan2(run) - closed.asin();
    if !(25.0..=78.0).contains(&radians.to_degrees()) {
        return None;
    }
    // Leave a panel gap at the rear. The bind pose is open, so solve for
    // the pivot of the negative rotation taking the back edge to the hood.
    let d = [0., 0.004, lift];
    let slide = la::dot3_seq(axis, d);
    let chord = sub(d, axis.map(|v| v * slide));
    let offset = sub(chord, cross(axis, chord).map(|v| v / (radians / 2.).tan()));
    let pivot = add(back, offset.map(|v| v / 2.));
    let mut hinge = Hinge {
        origin: mean(&side.bulbs).map(|v| v as f32),
        axis: axis.map(|v| v as f32),
        pivot: pivot.map(|v| v as f32),
        radians: radians as f32,
        slide: -slide as f32,
    };
    hinge.origin = hinge.close(hinge.origin, true);
    Some(hinge)
}

/// Two auxiliary lamps on a single loose, painted nose part, above a
/// separate pair of bumper headlights. Require matching lids on both sides.
pub(super) fn detect(d: &Drawable) -> Option<Pods> {
    let bones = &d.skeleton.as_ref()?.bones;
    let index = |name: &str| bones.iter().position(|b| b.name == name);
    let extras = [index("extralight_1")?, index("extralight_2")?];
    let bumper = index("bumper_f")?;
    let hood = index("bonnet")?;
    let part = usize::try_from(bones[extras[0]].parent).ok()?;
    let joint = bones.get(part)?;
    if !joint.name.starts_with("misc_")
        || joint.parent != 0
        || bones[extras[1]].parent != part as i64
        || bones.iter().filter(|b| b.parent == part as i64).count() != 2
        || bones
            .iter()
            .any(|b| b.name.starts_with("vw_pod_") || b.name == "light_cover")
        || [index("headlight_l")?, index("headlight_r")?]
            .iter()
            .any(|&i| bones[i].parent != bumper as i64)
    {
        return None;
    }
    let mut sides = [RaisedSide::default(), RaisedSide::default()];
    let mut owners = [None; 2];
    let lod = d.lods.iter().flatten().find(|l| !l.models.is_empty())?;
    for g in lod.models.iter().flat_map(|m| &m.geometries) {
        if !g.bone_palette.as_ref().is_some_and(|pal| {
            [part, extras[0], extras[1], hood, bumper]
                .iter()
                .any(|&i| pal.contains(&(i as i64)))
        }) {
            continue;
        }
        let material = d.shaders.get(g.shader_index as usize)?.name.as_deref()?;
        for (i, id) in dominant_bones(g)?.into_iter().enumerate() {
            let id = id as usize;
            if ![part, hood, bumper].contains(&id) && !extras.contains(&id) {
                continue;
            }
            let p: Point = std::array::from_fn(|k| g.vertices.positions.get_f64(i * 3 + k));
            let s = usize::from(p[0] > 0.);
            let side = &mut sides[s];
            if id == part || extras.contains(&id) {
                if p[0].abs() < 0.12 || p[1] < 0.75 || !p.iter().all(|v| v.is_finite()) {
                    return None;
                }
                if id == part {
                    if material == "vehicle_paint1" {
                        side.paint.push(p);
                    }
                } else {
                    if material != lamps::LAMP_SHADER
                        || owners[s].replace(id).is_some_and(|v| v != id)
                    {
                        return None;
                    }
                    side.bulbs.push(p);
                }
            } else if material == "vehicle_paint1" {
                if id == hood {
                    side.hood.push(p)
                } else {
                    side.bumper.push(p)
                }
            }
        }
    }
    if owners[0] == owners[1] {
        return None;
    }
    let hinges = [raised_hinge(&sides[0])?, raised_hinge(&sides[1])?];
    let [l, r] = &hinges;
    if (l.radians - r.radians).abs() > 0.03
        || (l.axis[1] + r.axis[1]).abs() > 0.03
        || !same_shape(
            &sides[0]
                .paint
                .iter()
                .map(|&[x, y, z]| [-x, y, z])
                .collect::<Vec<_>>(),
            &sides[1].paint,
        )
        || (l.origin[0] + r.origin[0]).abs() > 0.02
        || (l.origin[1] - r.origin[1]).abs() > 0.02
        || (l.origin[2] - r.origin[2]).abs() > 0.02
    {
        return None;
    }
    Some(Pods {
        bone: joint.name.clone(),
        beams: [l.origin, r.origin],
        hinges,
        reflectors: Reflectors::Custom(PodTreatment::Ruiner(sides.map(|s| bounds(&s.bulbs)))),
    })
}

// The game uses the joint for the flare and the light table for samples.
// Both should meet the front of the inner lens when the pods are open.
fn projector(suffix: &str, [lo, hi]: [Point; 2]) -> Point {
    let x = if suffix == "l" { 0.75 } else { 0.25 };
    [
        lo[0] + x * (hi[0] - lo[0]),
        hi[1] + 0.015,
        (lo[2] + hi[2]) / 2.,
    ]
}

pub(super) fn lamp_samples(
    bounds: &[[Point; 2]; 2],
    positions: &mut BTreeMap<String, [f32; 3]>,
    strips: &mut BTreeMap<String, Vec<[f32; 3]>>,
) {
    for (suffix, &area) in ["l", "r"].into_iter().zip(bounds) {
        let lens = projector(suffix, area).map(|v| v as f32);
        for key in [
            format!("headlight_{suffix}"),
            format!("headlight_hi_{suffix}"),
        ] {
            if let Some(p) = positions.get_mut(&key) {
                *p = lens;
                strips.insert(key, vec![lens]);
            }
        }
    }
}

fn place_projectors(bones: &mut [crate::ir::Bone], bounds: &[[Point; 2]; 2]) -> Result<(), String> {
    let worlds = worlds_any(bones)?;
    for (suffix, &area) in ["l", "r"].into_iter().zip(bounds) {
        let p = projector(suffix, area);
        for name in [
            format!("headlight_{suffix}"),
            format!("headlight_hi_{suffix}"),
        ] {
            if let Some((index, bone)) = bones.iter_mut().enumerate().find(|(_, b)| b.name == name)
            {
                let parent = worlds
                    .get(bone.parent as usize)
                    .ok_or("Missing beam parent")?;
                let local =
                    la::matvec3(&la::rot3(&la::try_inv4(parent)?), sub(p, la::trans(parent)));
                bone.translation = NdArray::from_f32(vec![3], &local.map(|v| v as f32));
                // The same bones skin the round bumper lenses. Rebase their
                // inverse binds too, or those lenses jump to the projector.
                let mut pose = worlds[index];
                for k in 0..3 {
                    pose[k][3] = p[k];
                }
                bone.inverse_bind = Some(m4_nd(&la::try_inv4(&pose)?));
            }
        }
    }
    Ok(())
}

// Track the original emissive faces even when signal conversion assigns
// them to the high beams. Let them borrow low-beam light on the moving pods.
pub(super) fn apply(
    d: &mut Drawable,
    pods: [usize; 2],
    hinges: &[Hinge; 2],
    bounds: &[[Point; 2]; 2],
) -> Result<(), String> {
    place_projectors(
        &mut d.skeleton.as_mut().ok_or("Missing lamp rig")?.bones,
        bounds,
    )?;
    for (side, suffix) in ["l", "r"].into_iter().enumerate() {
        let name = format!("headlight_{suffix}{}_pod", lamps::SPARE);
        let joint = signals::add_joint(d, &name, pods[side], &[hinges[side].origin])?
            .ok_or("Missing lamp housing")?;
        let [lo, hi] = bounds[side];
        for g in d
            .lods
            .iter_mut()
            .flatten()
            .flat_map(|l| &mut l.models)
            .flat_map(|m| &mut m.geometries)
        {
            if lamps::is_lamp(&d.shaders, g) {
                let mask: Vec<_> = tris(&g.indices)
                    .into_iter()
                    .map(|face| {
                        face.iter().all(|&i| {
                            (0..3).all(|k| {
                                (lo[k] - 0.005..=hi[k] + 0.005)
                                    .contains(&g.vertices.positions.get_f64(3 * i + k))
                            })
                        })
                    })
                    .collect();
                let count = mask.iter().filter(|&&v| v).count();
                if count > 0 && lamps::attach(g, &mask, joint) != count {
                    return Err(format!("Could not bind {name}"));
                }
            }
            close_pod(g, &hinges[side], [pods[side] as i64, joint as i64]);
        }
    }

    Ok(())
}

fn close_pod(g: &mut Geometry, hinge: &Hinge, joints: [i64; 2]) {
    if !g
        .bone_palette
        .as_ref()
        .is_some_and(|p| p.iter().any(|b| joints.contains(b)))
    {
        return;
    }
    let Some(ids) = dominant_bones(g) else { return };
    let rotate = |arr: &mut NdArray, point| {
        let stride = arr.shape.get(1).copied().unwrap_or(3);
        if stride < 3 || arr.size() != ids.len() * stride {
            return;
        }
        let mut data = arr.to_f32();
        for (row, id) in data.chunks_exact_mut(stride).zip(&ids) {
            if joints.contains(id) {
                let xyz = hinge.close([row[0], row[1], row[2]], point);
                row[..3].copy_from_slice(&xyz);
            }
        }
        *arr = NdArray::from_f32(arr.shape.clone(), &data);
    };
    let v = &mut g.vertices;
    rotate(&mut v.positions, true);
    for vec in v
        .normals
        .iter_mut()
        .chain(&mut v.tangents)
        .chain(v.extra_tangents.0.iter_mut().map(|(_, t)| t))
    {
        rotate(vec, false);
    }
    g.aabb_min = None;
    g.aabb_max = None;
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn projector_moves_without_pulling_the_round_lens_out_of_the_bumper() {
        let bone = |name: &str, parent| crate::ir::Bone {
            name: name.into(),
            parent,
            translation: NdArray::from_f32(vec![3], &[0., 0., 0.]),
            scale: NdArray::from_f32(vec![3], &[1.; 3]),
            rotation: NdArray::from_f32(vec![4], &[0., 0., 0., 1.]),
            ..Default::default()
        };
        let mut bones = [
            bone("chassis", -1),
            bone("bumper_f", 0),
            bone("headlight_l", 1),
        ];
        bones[1].rotation = NdArray::from_f32(vec![4], &[0., 0., 0.38268343, 0.9238795]);
        bones[1].translation = NdArray::from_f32(vec![3], &[-0.8, 1.6, -0.2]);
        let before = worlds_any(&bones).unwrap();
        bones[2].inverse_bind = Some(m4_nd(&la::inv4(&before[2])));
        let bounds = [
            [[-0.68, 2., -0.02], [-0.36, 2.11, 0.07]],
            [[0.36, 2., -0.02], [0.68, 2.11, 0.07]],
        ];
        place_projectors(&mut bones, &bounds).unwrap();
        let after = worlds_any(&bones).unwrap();
        assert_eq!(before[1], after[1]);
        assert!(la::norm3(sub(la::trans(&after[2]), projector("l", bounds[0]))) < 1e-6);
        let bind = bones[2].inverse_bind.as_ref().unwrap();
        let inverse = std::array::from_fn(|r| std::array::from_fn(|c| bind.get_f64(4 * r + c)));
        let skin = la::matmul4(&after[2], &inverse);
        for (a, b) in skin.iter().flatten().zip(la::EYE4.iter().flatten()) {
            assert!((a - b).abs() < 1e-6);
        }
    }

    #[test]
    fn project_both_beams_from_the_raised_lenses_only() {
        let bounds = [
            [[-0.68, 2., -0.02], [-0.36, 2.11, 0.07]],
            [[0.36, 2., -0.02], [0.68, 2.11, 0.07]],
        ];
        let mut positions = BTreeMap::from([
            ("headlight_l".to_string(), [-0.3, 2.2, -0.3]),
            ("headlight_r".to_string(), [0.3, 2.2, -0.3]),
            ("headlight_hi_r".to_string(), [0.3, 2.2, -0.3]),
            ("taillight_l".to_string(), [-0.4, -2., 0.1]),
        ]);
        let mut strips =
            BTreeMap::from([("headlight_l".to_string(), vec![positions["headlight_l"]])]);
        lamp_samples(&bounds, &mut positions, &mut strips);
        assert_eq!(positions["headlight_l"], [-0.44, 2.125, 0.025]);
        assert_eq!(positions["headlight_hi_r"], [0.44, 2.125, 0.025]);
        assert_eq!(positions["headlight_r"], positions["headlight_hi_r"]);
        assert_eq!(strips["headlight_l"], [positions["headlight_l"]]);
        assert!(!positions.contains_key("headlight_hi_l"));
        assert_eq!(positions["taillight_l"], [-0.4, -2., 0.1]);
        assert_eq!(strips.len(), 3);
    }

    #[test]
    fn raised_pair_needs_a_hood_seam_and_lower_lip() {
        let mut side = RaisedSide::default();
        for i in 0..=20 {
            let x = 0.3 + i as f64 * 0.02;
            let y = 2.15 - 0.4 * x;
            side.paint.extend([[x, y, 0.05], [x, y + 0.24, 0.15]]);
            side.hood.push([x, y - 0.005, 0.07]);
            side.bumper.push([x, y + 0.24, -0.06]);
            if (2..=18).contains(&i) {
                side.bulbs.push([x, y + 0.15, 0.02]);
            }
        }
        let right = raised_hinge(&side).unwrap();
        assert!((53.0..63.0).contains(&right.radians.to_degrees()));
        for points in [
            &mut side.paint,
            &mut side.hood,
            &mut side.bumper,
            &mut side.bulbs,
        ] {
            for p in points {
                p[0] = -p[0];
            }
        }
        let left = raised_hinge(&side).unwrap();
        assert!((left.axis[1] + right.axis[1]).abs() < 1e-5);
        assert!((left.radians - right.radians).abs() < 1e-5);
        side.bumper[10][2] = 0.12;
        assert!(raised_hinge(&side).is_none());
        side.bumper[10][2] = -0.06;
        side.hood.clear();
        assert!(raised_hinge(&side).is_none());
    }

    #[test]
    fn closed_bind_pose_only_moves_the_pod_and_its_bulbs() {
        let mut geometry = Geometry::default();
        let g = &mut geometry;
        g.bone_palette = Some(vec![0, 1]);
        g.vertices.positions = NdArray::from_f32(vec![9, 3], &[-0.45, 2., 0.1].repeat(9));
        let mut ids = [0; 36];
        ids[..24].fill(1);
        g.vertices.blend_indices = Some(NdArray::from_u8(vec![9, 4], &ids));
        g.vertices.blend_weights = Some(NdArray::from_u8(vec![9, 4], &[255, 0, 0, 0].repeat(9)));
        g.vertices.normals = Some(NdArray::from_f32(vec![9, 3], &[0., 1., 0.].repeat(9)));
        g.vertices.tangents = Some(NdArray::from_f32(vec![9, 4], &[0., 0., 1., -1.].repeat(9)));
        let hinge = Hinge {
            origin: [-0.35, 2., 0.1],
            axis: [1., 0., 0.],
            pivot: [-0.35, 1.9, 0.2],
            radians: std::f32::consts::FRAC_PI_2,
            slide: 0.,
        };
        let original = g.vertices.positions.to_f32();
        close_pod(g, &hinge, [1, 2]);
        let pos = g.vertices.positions.to_f32();
        let normals = g.vertices.normals.as_ref().unwrap().to_f32();
        let tangents = g.vertices.tangents.as_ref().unwrap().to_f32();
        assert!((pos[1] - 1.8).abs() < 1e-5);
        assert!((pos[2] - 0.1).abs() < 1e-5);
        assert!((normals[2] + 1.).abs() < 1e-5);
        assert!((tangents[1] - 1.).abs() < 1e-5);
        assert_eq!(tangents[3], -1.);
        assert_eq!(&pos[18..], &original[18..]);
        assert_eq!(&normals[18..21], &[0., 1., 0.]);
    }
}
