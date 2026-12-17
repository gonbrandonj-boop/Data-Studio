//! The DirectXMath operations the client's posing uses, in `f32`, on row-major matrices that act on row vectors
//! (`v * M`).
//!
//! The formulas are the scalar (`_XM_NO_INTRINSICS_`) paths of the Windows SDK headers
//! (`um\DirectXMathMatrix.inl:1878-1912` for `XMMatrixRotationQuaternion`, `um\DirectXMathMisc.inl:302-353` for
//! `XMQuaternionSlerpV`). The client is built with the SSE paths, whose rounding order and `sin`/`atan2` approximations
//! differ in the last bits; results agree to float precision, not bit for bit.

/// A row-major 4x4 matrix in `_11.._44` order (the `Mat4.m` array): translation is
/// elements 12, 13 and 14.
pub type Mat4 = [f32; 16];

/// The identity matrix.
pub const IDENTITY: Mat4 = [
    1.0, 0.0, 0.0, 0.0, //
    0.0, 1.0, 0.0, 0.0, //
    0.0, 0.0, 1.0, 0.0, //
    0.0, 0.0, 0.0, 1.0,
];

/// `a * b` (`XMMatrixMultiply`): with row vectors, `v * (a * b)` applies `a` first.
pub fn multiply(a: &Mat4, b: &Mat4) -> Mat4 {
    let mut out = [0f32; 16];
    for row in 0..4 {
        for column in 0..4 {
            out[row * 4 + column] = a[row * 4] * b[column]
                + a[row * 4 + 1] * b[4 + column]
                + a[row * 4 + 2] * b[8 + column]
                + a[row * 4 + 3] * b[12 + column];
        }
    }
    out
}

/// `XMMatrixRotationQuaternion` for `(x, y, z, w)`, `w` the scalar (`DirectXMathMatrix.inl:1878-1912`). The quaternion is
/// used as given (no normalisation), as the client passes the slerp result straight in.
pub fn rotation_quaternion(q: [f32; 4]) -> Mat4 {
    let [qx, qy, qz, qw] = q;
    let (qxx, qyy, qzz) = (qx * qx, qy * qy, qz * qz);
    [
        1.0 - 2.0 * qyy - 2.0 * qzz,
        2.0 * qx * qy + 2.0 * qz * qw,
        2.0 * qx * qz - 2.0 * qy * qw,
        0.0,
        2.0 * qx * qy - 2.0 * qz * qw,
        1.0 - 2.0 * qxx - 2.0 * qzz,
        2.0 * qy * qz + 2.0 * qx * qw,
        0.0,
        2.0 * qx * qz + 2.0 * qy * qw,
        2.0 * qy * qz - 2.0 * qx * qw,
        1.0 - 2.0 * qxx - 2.0 * qyy,
        0.0,
        0.0,
        0.0,
        0.0,
        1.0,
    ]
}

/// `XMQuaternionSlerpV` (`DirectXMathMisc.inl:302-353`): the shortest path (the second quaternion's weight takes the
/// sign of the dot product), plain linear weights `(1 - t, t)` once `cos >= 1 - 1e-5`, `t` unclamped, and no
/// normalisation of the result.
pub fn slerp(q0: [f32; 4], q1: [f32; 4], t: f32) -> [f32; 4] {
    const ONE_MINUS_EPSILON: f32 = 1.0 - 0.00001;
    let mut cos_omega = q0[0] * q1[0] + q0[1] * q1[1] + q0[2] * q1[2] + q0[3] * q1[3];
    let sign = if cos_omega < 0.0 { -1.0 } else { 1.0 };
    cos_omega *= sign;
    let use_sine = cos_omega < ONE_MINUS_EPSILON;
    let sin_omega = (1.0 - cos_omega * cos_omega).sqrt();
    let omega = sin_omega.atan2(cos_omega);
    let v01 = [1.0 - t, t];
    let (s0, s1) = if use_sine {
        let inverse = 1.0 / sin_omega;
        (
            (v01[0] * omega).sin() * inverse,
            (v01[1] * omega).sin() * inverse,
        )
    } else {
        (v01[0], v01[1])
    };
    let s1 = s1 * sign;
    [
        q0[0] * s0 + q1[0] * s1,
        q0[1] * s0 + q1[1] * s1,
        q0[2] * s0 + q1[2] * s1,
        q0[3] * s0 + q1[3] * s1,
    ]
}

/// `XMVectorLerp`: `a + (b - a) * t` (`DirectXMathVector.inl`, `Length = V1 - V0; Result = Length * t + V0`).
pub fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        (b[0] - a[0]) * t + a[0],
        (b[1] - a[1]) * t + a[1],
        (b[2] - a[2]) * t + a[2],
    ]
}

/// `S * M * S` with `S = diag(1, 1, -1, 1)`: the client-space matrix mirrored through the XY plane (left-handed to
/// right-handed). On the row-major array that negates exactly the elements with one index equal to 2: 2, 6, 8, 9, 11
/// and 14 (`verify-models.json`, section 5, checked against the products).
///
/// The stored row-major row-vector array is also the column-major storage of the same transform for column vectors,
/// so the mirrored array can be handed to a column-major, column-vector API (`Matrix4.fromArray`) as it is.
pub fn mirror_matrix(m: &mut Mat4) {
    for i in [2, 6, 8, 9, 11, 14] {
        m[i] = -m[i];
    }
}

/// The client-space quaternion `(x, y, z, w)` mirrored through the XY plane: `(-x, -y, z, w)` (the rotation
/// `S * R(q) * S`; `verify-models.json`, section 5).
pub fn mirror_quaternion(q: [f32; 4]) -> [f32; 4] {
    [-q[0], -q[1], q[2], q[3]]
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    fn close(a: &[f32], b: &[f32]) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-5)
    }

    #[test]
    fn identity_quaternion_is_the_identity_matrix() {
        assert_eq!(rotation_quaternion([0.0, 0.0, 0.0, 1.0]), IDENTITY);
    }

    #[test]
    fn quarter_turn_about_y_matches_directxmath_row_order() {
        // XMMatrixRotationY(pi/2): row 0 = (cos, 0, -sin), row 2 = (sin, 0, cos).
        let h = std::f32::consts::FRAC_PI_4;
        let m = rotation_quaternion([0.0, h.sin(), 0.0, h.cos()]);
        assert!(close(&m[0..3], &[0.0, 0.0, -1.0]));
        assert!(close(&m[8..11], &[1.0, 0.0, 0.0]));
        // Row vector x = (1, 0, 0) maps to (0, 0, -1).
    }

    #[test]
    fn slerp_takes_the_short_way_and_lerps_when_close() {
        let a = [0.0, 0.0, 0.0, 1.0];
        let b = [0.0, 0.0, 0.0, -1.0];
        // Opposite signs are the same rotation: the result stays a (sign flipped weight on b).
        assert!(close(&slerp(a, b, 0.5), &a));
        let c = [0.0, (0.5f32).sin(), 0.0, (0.5f32).cos()];
        let mid = slerp(a, c, 0.5);
        assert!(close(&mid, &[0.0, (0.25f32).sin(), 0.0, (0.25f32).cos()]));
        // Unclamped: t = 2 extrapolates.
        let far = slerp(a, c, 2.0);
        assert!(close(&far, &[0.0, (1.0f32).sin(), 0.0, (1.0f32).cos()]));
    }

    #[test]
    fn multiply_composes_row_vector_transforms_left_first() {
        let mut t = IDENTITY;
        t[12] = 1.0;
        let r = rotation_quaternion([
            0.0,
            std::f32::consts::FRAC_PI_4.sin(),
            0.0,
            std::f32::consts::FRAC_PI_4.cos(),
        ]);
        // Translate then rotate: (0,0,0) -> (1,0,0) -> (0,0,-1).
        let m = multiply(&t, &r);
        assert!(close(&m[12..15], &[0.0, 0.0, -1.0]));
    }

    #[test]
    fn mirroring_a_matrix_equals_s_m_s() {
        let m: Mat4 = std::array::from_fn(|i| i as f32 + 1.0);
        let s = {
            let mut s = IDENTITY;
            s[10] = -1.0;
            s
        };
        let expected = multiply(&multiply(&s, &m), &s);
        let mut mirrored = m;
        mirror_matrix(&mut mirrored);
        assert_eq!(mirrored, expected);
    }

    #[test]
    fn mirroring_a_quaternion_equals_mirroring_its_matrix() {
        let n = (0.1f32 * 0.1 + 0.7 * 0.7 + 0.3 * 0.3 + 0.6 * 0.6).sqrt();
        let q = [0.1 / n, 0.7 / n, 0.3 / n, 0.6 / n];
        let mut m = rotation_quaternion(q);
        mirror_matrix(&mut m);
        assert!(close(&m, &rotation_quaternion(mirror_quaternion(q))));
    }
}
