//! The client's left-handed space converted for a right-handed, Y-up, column-vector renderer (three.js), baked into
//! the data (`verify-models.json`, section 5, whose arithmetic the verifier checked):
//! - positions and normals mirror Z: `(x, y, z) -> (x, y, -z)`;
//! - matrices become `S * M * S` ([`super::math::mirror_matrix`]: elements 2, 6, 8, 9, 11, 14 negated);
//! - each triangle swaps two indices (`a, b, c -> a, c, b`): the client's clockwise front faces
//!   stay front faces under a counter-clockwise convention after the mirror;
//! - UVs are unchanged (the client passes them through);
//! - a model facing local -Z in the client faces +Z afterwards.

use super::math::mirror_matrix;
use super::{PreviewModel, Space};

fn mirror_points(values: &mut [f32]) {
    for p in values.as_chunks_mut::<3>().0 {
        p[2] = -p[2];
    }
}

/// Converts a client-space model in place. A model already converted is left as it is.
pub fn to_right_handed(model: &mut PreviewModel) {
    if model.space == Space::RightHanded {
        return;
    }
    for mesh in &mut model.meshes {
        mirror_points(&mut mesh.positions);
        mirror_points(&mut mesh.normals);
        for t in mesh.indices.as_chunks_mut::<3>().0 {
            t.swap(1, 2);
        }
    }
    if let Some(skeleton) = &mut model.skeleton {
        for joint in &mut skeleton.joints {
            mirror_matrix(&mut joint.inverse_bind);
        }
    }
    if let Some(animation) = &mut model.vertex_animation {
        for frame in &mut animation.frames {
            mirror_points(&mut frame.positions);
            mirror_points(&mut frame.normals);
        }
    }
    let (lo, hi) = (model.bounds_min[2], model.bounds_max[2]);
    model.bounds_min[2] = -hi;
    model.bounds_max[2] = -lo;
    model.space = Space::RightHanded;
}
