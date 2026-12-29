//! Give a verified transverse lamp pivot an independent door actuator.
//! The roof remains available for a real convertible animation.
use super::{attach, group, matrix, nd, shape, worlds_any, Dict, Fragment, NdArray, Value, XYZ};
use crate::hashes::{bone_tag, joaat};

const DOOR: &str = "door_dside_r";
const BEAMS: [&str; 4] = [
    "headlight_l",
    "headlight_r",
    "headlight_hi_l",
    "headlight_hi_r",
];

pub fn available(f: &Fragment) -> bool {
    let Some(sk) = &f.drawable.skeleton else {
        return false;
    };
    let Some(b) = &f.bound else { return false };
    let tag = bone_tag(DOOR) as i64;
    let occupied = |name: &str| {
        [
            DOOR,
            "door_pside_r",
            "door_droop_dside_r",
            "window_lr",
            "seat_dside_r",
        ]
        .iter()
        .any(|n| name.eq_ignore_ascii_case(n))
    };
    let mut covers = sk
        .bones
        .iter()
        .filter(|j| j.name.eq_ignore_ascii_case("light_cover"));
    let Some(cover) = covers.next() else {
        return false;
    };
    covers.next().is_none()
        && cover.parent == 0
        && sk
            .bones
            .first()
            .is_some_and(|j| j.name.eq_ignore_ascii_case("chassis"))
        && !sk.bones.iter().any(|j| occupied(&j.name) || j.tag == tag)
        && !f
            .groups
            .iter()
            .any(|g| g.name.as_deref().is_some_and(occupied))
        && !f
            .children
            .iter()
            .any(|c| c.bone_tag == cover.tag || c.bone_tag == tag)
        && f.groups
            .first()
            .is_some_and(|g| matches!(g.parent_index, -1 | 255))
        && f.groups.len() < 255
        && f.children.len() < 255
        && b.kind == "composite"
        && b.children.len() == f.children.len()
        && b.transforms.len() == f.children.len()
}

pub(crate) fn convert(f: &mut Fragment, degrees: f32) -> Result<(), String> {
    if !available(f) || !(0. < degrees && degrees <= 90.) {
        return Err("No free rear-left lamp actuator".into());
    }
    let bones = &mut f.drawable.skeleton.as_mut().unwrap().bones;
    let pivot = bones
        .iter()
        .position(|j| j.name.eq_ignore_ascii_case("light_cover"))
        .unwrap();
    let worlds = worlds_any(bones)?;
    let left = bones
        .iter()
        .position(|j| j.name.eq_ignore_ascii_case("headlight_l") && j.parent == pivot as i64)
        .ok_or("Missing left lamp on shared hinge")?;
    let centre = [0, 1, 2].map(|i| worlds[left][i][3] as f32);
    let tag = bone_tag(DOOR) as i64;
    let old = bones[pivot].tag;
    bones[pivot].name = DOOR.into();
    bones[pivot].name_hash = joaat(DOOR) as i64;
    bones[pivot].tag = tag;
    bones[pivot].flags |= 0x09; // RotateX and LimitRotation

    // Skinning keeps the closed pose. Cancel pitch at full extension so
    // the light cones shine down the road instead of following the lids up.
    let half = -0.5 * degrees.to_radians();
    let mut rotated = vec![false; bones.len()];
    for (i, j) in bones.iter_mut().enumerate() {
        if j.parent == pivot as i64 && BEAMS.iter().any(|name| j.name.eq_ignore_ascii_case(name)) {
            j.rotation = NdArray::from_f32(vec![4], &[half.sin(), 0., 0., half.cos()]);
            j.extras.set("popup_aim", true);
            j.inverse_bind = None;
            rotated[i] = true;
        }
    }
    for j in bones.iter_mut() {
        if rotated.get(j.parent as usize) == Some(&true) {
            j.inverse_bind = None;
        }
    }

    let mut joints = match f.drawable.extras.get("joints") {
        Some(Value::Dict(j)) => j.clone(),
        _ => Dict::new(),
    };
    let mut limits = joints
        .get("rotation_limits")
        .and_then(Value::as_seq)
        .unwrap_or_default()
        .to_vec();
    limits.retain(|l| l.get("bone_id").and_then(Value::as_int) != Some(old as i128));
    let mut item = Dict::new();
    item.set("bone_id", tag);
    item.set("min", nd([0.; 3]));
    item.set("max", nd([degrees.to_radians(), 0., 0.]));
    limits.push(Value::Dict(item));
    joints.set("rotation_limits", Value::List(limits));
    f.drawable.extras.set("joints", Value::Dict(joints));

    // RAGE discovers the door through a physical child. Keep its small
    // collision box local to the left lamp, clear of the gap between pods.
    let g = group(f, DOOR, 0);
    attach(
        f,
        shape([0.09, 0.07, 0.04]),
        matrix(centre, XYZ),
        1.2,
        tag,
        g,
    )
    .ok_or("Cannot attach lamp hinge")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::{Bone, Bound, FragmentGroup, Skeleton};

    fn fixture() -> Fragment {
        let bone = |name: &str, parent, at: [f32; 3]| Bone {
            name: name.into(),
            tag: bone_tag(name) as i64,
            parent,
            translation: NdArray::from_f32(vec![3], &at),
            rotation: NdArray::from_f32(vec![4], &[0., 0., 0., 1.]),
            scale: NdArray::from_f32(vec![3], &[1.; 3]),
            ..Default::default()
        };
        let mut f = Fragment::default();
        f.drawable.skeleton = Some(Skeleton {
            bones: vec![
                bone("chassis", -1, [0.; 3]),
                bone("light_cover", 0, [0., 1.5, 0.26]),
                bone("headlight_l", 1, [-0.49, 0.11, -0.11]),
                bone("headlight_r", 1, [0.49, 0.11, -0.11]),
                bone("roof_a", 0, [0., 0.1, 1.]),
            ],
            ..Default::default()
        });
        f.groups.push(FragmentGroup {
            parent_index: 255,
            ..Default::default()
        });
        f.bound = Some(Bound {
            kind: "composite".into(),
            ..Default::default()
        });
        f
    }

    #[test]
    fn moving_the_lights_preserves_the_roof_and_aims_both_beams() {
        let mut f = fixture();
        convert(&mut f, 50.).unwrap();
        let bones = &f.drawable.skeleton.as_ref().unwrap().bones;
        assert_eq!(bones[1].name, DOOR);
        assert_eq!(bones[4].name, "roof_a");
        assert_eq!(bones[4].parent, 0);
        assert_eq!(f.children[0].bone_tag, bones[1].tag);
        assert_eq!(f.bound.unwrap().children.len(), 1);
        for lamp in &bones[2..4] {
            assert_eq!(lamp.parent, 1);
            assert!((lamp.rotation.get_f64(0) + 25f64.to_radians().sin()).abs() < 1e-6);
        }
    }

    #[test]
    fn occupied_slots_and_inconsistent_physics_are_left_alone() {
        for name in [DOOR, "door_pside_r", "window_lr", "seat_dside_r"] {
            let mut f = fixture();
            f.drawable.skeleton.as_mut().unwrap().bones[4].name = name.into();
            assert!(convert(&mut f, 50.).is_err());
            assert_eq!(f.drawable.skeleton.unwrap().bones[1].name, "light_cover");
        }
        let mut f = fixture();
        f.bound.as_mut().unwrap().children.push(Bound::default());
        assert!(!available(&f));
    }
}
