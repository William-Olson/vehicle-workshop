//! Recover paired headlight hinges from two static poses of the same part.
//! All positions here are in the source car's chassis frame, in metres.
use super::mods::dominant_bones;
use crate::ir::Drawable;
use crate::skeleton::{
    derive::cross,
    la::{self, M3},
};
use std::collections::HashSet;

pub(super) type Point = [f64; 3];
pub(super) fn sub(a: Point, b: Point) -> Point {
    std::array::from_fn(|i| a[i] - b[i])
}
pub(super) fn add(a: Point, b: Point) -> Point {
    std::array::from_fn(|i| a[i] + b[i])
}
pub(super) fn unit(a: Point) -> Option<Point> {
    let len = la::norm3(a);
    (len > 1e-6).then(|| a.map(|v| v / len))
}
pub(super) fn mean(points: &[Point]) -> Point {
    points
        .iter()
        .copied()
        .fold([0.; 3], add)
        .map(|x| x / points.len() as f64)
}

#[derive(Debug, Clone)]
pub struct Hinge {
    pub origin: [f32; 3],
    pub axis: [f32; 3],
    pub pivot: [f32; 3],
    pub radians: f32,
    pub slide: f32,
}
#[derive(Debug, Clone)]
pub struct Pods {
    pub bone: String,
    pub hinges: [Hinge; 2],
    pub(crate) reflectors: Reflectors,
    pub(crate) beams: [[f32; 3]; 2],
}

#[derive(Debug, Clone)]
pub(crate) enum Reflectors {
    Chrome(i64),
    Custom(super::model_customizations::PodTreatment),
}

// Three well-spaced landmarks define a frame independent of vertex order,
// seams, material splits and tessellation order. Ties may give a different
// frame, so never accept a fit without checking the entire cloud both ways.
fn frame(points: &[Point]) -> Option<(Point, M3)> {
    let farthest = |from| {
        points.iter().copied().max_by(|a, b| {
            let dist = |p| la::norm3(sub(p, from));
            dist(*a).total_cmp(&dist(*b))
        })
    };
    let mut a = farthest(mean(points))?;
    for _ in 0..2 {
        a = farthest(a)?
    }
    let b = farthest(a)?;
    let x = unit(sub(b, a))?;
    let normal = |p| cross(x, sub(p, a));
    let z = unit(
        points
            .iter()
            .copied()
            .map(normal)
            .max_by(|a, b| la::norm3(*a).total_cmp(&la::norm3(*b)))?,
    )?;
    Some((a, [x, cross(z, x), z]))
}

pub(super) fn same_shape(a: &[Point], b: &[Point]) -> bool {
    // Half-millimetre cells. Look across cell boundaries, including on
    // negative coordinates. Duplicated seam vertices have no extra weight.
    let key = |p: Point| p.map(|x| (x * 2000.).floor() as i32);
    let covers = |src: &[Point], dst: &[Point]| {
        let cells: HashSet<_> = src.iter().copied().map(key).collect();
        dst.iter().all(|&p| {
            let [x, y, z] = key(p);
            (x - 1..=x + 1).any(|i| {
                (y - 1..=y + 1).any(|j| (z - 1..=z + 1).any(|k| cells.contains(&[i, j, k])))
            })
        })
    };
    covers(a, b) && covers(b, a)
}

fn fit(closed: &[Point], raised: &[Point], centre: Point) -> Option<Hinge> {
    let (a, from) = frame(closed)?;
    let (b, to) = frame(raised)?;
    let r = la::matmul3(&la::transpose3(&to), &from);
    let radians = ((r[0][0] + r[1][1] + r[2][2] - 1.) / 2.).acos();
    let axis = unit([r[2][1] - r[1][2], r[0][2] - r[2][0], r[1][0] - r[0][1]])?;
    let apply = |p| add(b, la::matvec3(&r, sub(p, a)));
    let d = sub(apply(centre), centre);
    let slide = la::dot3_seq(axis, d);
    if !(8.0..=90.).contains(&radians.to_degrees())
        || axis[0] < 0.7
        || slide.abs() > 0.015
        || !(0.025..0.45).contains(&d[2])
        || !same_shape(
            &closed.iter().copied().map(apply).collect::<Vec<_>>(),
            raised,
        )
    {
        return None;
    }
    // The displacement perpendicular to the axis is a chord. Its midpoint
    // plus the perpendicular bisector locates the centre of rotation.
    let chord = sub(d, axis.map(|x| x * slide));
    let offset = add(chord, cross(axis, chord).map(|x| x / (radians / 2.).tan()));
    let pivot = add(centre, offset.map(|x| x / 2.));
    let small = |p: Point| p.map(|x| x as f32);
    Some(Hinge {
        origin: small(centre),
        axis: small(axis),
        pivot: small(pivot),
        radians: radians as f32,
        slide: slide as f32,
    })
}

pub(super) fn bounds(points: &[Point]) -> [Point; 2] {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for p in points {
        for i in 0..3 {
            lo[i] = lo[i].min(p[i]);
            hi[i] = hi[i].max(p[i]);
        }
    }
    [lo, hi]
}

/// Extra children on a repurposed actuator may be lamp housings. Require
/// all their weighted vertices to be close to one of the two lamps. Empty
/// markers at the hinge are fine. Never swing an unrelated panel with it.
pub fn housing_children(d: &Drawable, parent: usize, lights: [Point; 2]) -> bool {
    let Some(rig) = &d.skeleton else { return false };
    let mut children = HashSet::new();
    for (i, bone) in rig
        .bones
        .iter()
        .enumerate()
        .filter(|(_, b)| b.parent == parent as i64)
    {
        if bone.name.starts_with("headlight_") {
            continue;
        }
        if !bone.name.starts_with("misc_") || rig.bones.iter().any(|child| child.parent == i as i64)
        {
            return false;
        }
        children.insert(i as i64);
    }
    if children.is_empty() {
        return true;
    }
    let near = |p: Point| lights.iter().any(|&lamp| la::norm3(sub(p, lamp)) < 0.4);
    let mut sides = [false; 2];
    for m in d.lods.iter().flatten().flat_map(|l| &l.models) {
        if !m.skinned && children.contains(&m.bone_index) {
            return false;
        }
        for g in &m.geometries {
            if !g
                .bone_palette
                .as_ref()
                .is_some_and(|p| p.iter().any(|i| children.contains(i)))
            {
                continue;
            }
            let Some(ids) = dominant_bones(g) else {
                return false;
            };
            for (i, id) in ids.iter().enumerate() {
                if !children.contains(id) {
                    continue;
                }
                let p = std::array::from_fn(|k| g.vertices.positions.get_f64(3 * i + k));
                if !near(p) {
                    return false;
                }
                sides[usize::from(p[0] > 0.)] = true;
            }
        }
    }
    sides == [true, true]
}

pub fn detect(stock: &Drawable, part: &Drawable, bone: &str, beams: [[f32; 3]; 2]) -> Option<Pods> {
    let bones = &stock.skeleton.as_ref()?.bones;
    let index = bones
        .iter()
        .position(|b| b.name.eq_ignore_ascii_case(bone))?;
    if bones[index].parent != 0
        || bones
            .iter()
            .any(|b| b.name.starts_with("vw_pod_") || b.parent == index as i64)
    {
        return None;
    }
    let mut closed = [vec![], vec![]];
    let mut raised = [vec![], vec![]];
    let mut lenses = [vec![], vec![]];
    let mut chrome = std::collections::BTreeMap::<i64, [Vec<Point>; 2]>::new();
    for (d, base) in [(stock, true), (part, false)] {
        let lod = d.lods.iter().flatten().find(|l| !l.models.is_empty())?;
        for g in lod.models.iter().flat_map(|m| &m.geometries) {
            let ids = if base {
                if !g
                    .bone_palette
                    .as_ref()
                    .is_some_and(|p| p.contains(&(index as i64)))
                {
                    continue;
                }
                Some(dominant_bones(g)?)
            } else {
                None
            };
            let material = d.shaders.get(g.shader_index as usize)?.name.as_deref()?;
            for i in 0..g.vertices.count() {
                if ids.as_ref().is_some_and(|ids| ids[i] != index as i64) {
                    continue;
                }
                let p: Point = std::array::from_fn(|k| g.vertices.positions.get_f64(3 * i + k));
                let side = usize::from(p[0] > 0.);
                let light = beams[side].map(f64::from);
                if !p.iter().all(|x| x.is_finite() && x.abs() < 10.)
                    || p[1] < 0.5
                    || p[0].abs() < 0.05
                    || light[0] * p[0] <= 0.
                    || la::norm3(sub(p, light)) > 0.75
                {
                    return None;
                }
                if base {
                    closed[side].push(p);
                    match material {
                        "vehicle_badges" | "vehicle_vehglass" | "vehicle_vehglass_inner" => {
                            lenses[side].push(p)
                        }
                        "vehicle_mesh" => chrome.entry(g.shader_index).or_default()[side].push(p),
                        _ => (),
                    }
                } else {
                    raised[side].push(p)
                }
            }
        }
    }
    // The bowls and lens decals meet along the same rim. Trim or paint
    // sharing the texture elsewhere must never become part of a lamp.
    let mut matching = chrome.iter().filter(|(_, bowls)| {
        (0..2).all(|i| {
            let cover = bounds(&lenses[i]);
            let bowl = bounds(&bowls[i]);
            lenses[i].len() >= 12
                && bowls[i].len() >= 12
                && (0..2).all(|k| la::norm3(sub(cover[k], bowl[k])) < 0.003)
        })
    });
    let (&bowls, _) = matching.next()?;
    if matching.next().is_some() {
        return None;
    }
    let side = |i: usize| {
        let beam = beams[i].map(f64::from);
        if !raised[i].iter().any(|&p| la::norm3(sub(p, beam)) < 0.10) {
            return None;
        }
        fit(&closed[i], &raised[i], mean(&lenses[i]))
    };
    let hinges = [side(0)?, side(1)?];
    let [l, r] = &hinges;
    let mirror = |a: [f32; 3], b: [f32; 3]| {
        (a[0] + b[0]).abs() < 0.03 && (a[1] - b[1]).abs() < 0.03 && (a[2] - b[2]).abs() < 0.03
    };
    if (l.radians - r.radians).abs() > 0.03
        || !mirror(l.origin, r.origin)
        || !mirror(l.pivot, r.pivot)
        || !mirror(l.axis, r.axis.map(|v| -v))
    {
        return None;
    }
    Some(Pods {
        bone: bone.to_owned(),
        hinges,
        reflectors: Reflectors::Chrome(bowls),
        beams,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allows_paired_housings_but_leaves_remote_panels_alone() {
        use crate::ir::{Bone, Geometry, Lod, Model, Skeleton};
        use crate::value::NdArray;
        let mut d = Drawable::default();
        let mut rig = Skeleton::default();
        for (name, parent) in [("chassis", -1), ("scoop", 0), ("misc_c", 1), ("misc_q", 1)] {
            rig.bones.push(Bone {
                name: name.into(),
                parent,
                ..Default::default()
            });
        }
        d.skeleton = Some(rig);
        let mut g = Geometry::default();
        g.bone_palette = Some(vec![2, 3]);
        g.vertices.positions = NdArray::from_f32(vec![2, 3], &[-0.5, 2., 0.1, 0.5, 2., 0.1]);
        g.vertices.blend_indices = Some(NdArray::from_u8(vec![2, 4], &[0, 0, 0, 0, 1, 0, 0, 0]));
        g.vertices.blend_weights = Some(NdArray::from_u8(vec![2, 4], &[255, 0, 0, 0].repeat(2)));
        d.lods.push(Some(Lod {
            models: vec![Model {
                geometries: vec![g],
                skinned: true,
                ..Default::default()
            }],
            ..Default::default()
        }));
        let lamps = [[-0.5, 2., 0.], [0.5, 2., 0.]];
        assert!(housing_children(&d, 1, lamps));
        d.lods[0].as_mut().unwrap().models[0].geometries[0]
            .vertices
            .positions = NdArray::from_f32(vec![2, 3], &[-0.5, -1., 0.1, 0.5, 2., 0.1]);
        assert!(!housing_children(&d, 1, lamps));
    }

    #[test]
    fn recovers_a_rigid_opening_without_vertex_correspondence() {
        let points = [
            [0.2, 1.7, 0.31],
            [0.6, 1.83, 0.22],
            [0.32, 2.06, 0.18],
            [0.57, 1.88, 0.25],
            [0.32, 1.76, 0.21],
        ];
        let centre = mean(&points);
        let angle = 34_f64.to_radians();
        let (s, c) = angle.sin_cos();
        let mut raised = points.map(|[x, y, z]| {
            [
                x + 0.002,
                1.7 + c * (y - 1.7) - s * (z - 0.3),
                0.3 + s * (y - 1.7) + c * (z - 0.3),
            ]
        });
        raised.reverse();
        let h = fit(&points, &raised, centre).unwrap();
        assert!((h.radians - angle as f32).abs() < 1e-5);
        assert!((h.pivot[1] - 1.7).abs() < 1e-5 && (h.pivot[2] - 0.3).abs() < 1e-5);
        assert!((h.slide - 0.002).abs() < 1e-5);
        raised[1][1] += 0.01;
        assert!(fit(&points, &raised, centre).is_none());
        assert!(fit(&points, &points, centre).is_none());
    }
}
