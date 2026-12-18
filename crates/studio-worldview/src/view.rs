//! The camera's matrices and rays (Direct3D's left-handed space, y up, row vectors) and the light a `look` gives.

use crate::protocol::{Lighting, Look, Season};

pub type V3 = [f32; 3];
/// Row-major, for row vectors: `v' = v * M`.
pub type M4 = [[f32; 4]; 4];

/// The vertical field of view: 60 degrees.
pub const FOV_Y: f32 = std::f32::consts::FRAC_PI_3;
pub const NEAR: f32 = 0.5;

pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

pub fn scale(a: V3, s: f32) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}

pub fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// `a` at length 1; `None` when it has no length.
pub fn unit(a: V3) -> Option<V3> {
    let length = dot(a, a).sqrt();
    (length > 1e-6 && length.is_finite()).then(|| scale(a, 1.0 / length))
}

/// The camera's axes: right, up, forward. Looking straight up or down, +z is the picture's up.
pub fn axes(eye: V3, target: V3) -> (V3, V3, V3) {
    let forward = unit(sub(target, eye)).unwrap_or([0.0, 0.0, 1.0]);
    let right = unit(cross([0.0, 1.0, 0.0], forward))
        .or_else(|| unit(cross([0.0, 0.0, 1.0], forward)))
        .unwrap_or([1.0, 0.0, 0.0]);
    (right, cross(forward, right), forward)
}

fn mul(a: &M4, b: &M4) -> M4 {
    let mut out = [[0.0; 4]; 4];
    for (r, row) in out.iter_mut().enumerate() {
        for (c, cell) in row.iter_mut().enumerate() {
            *cell = (0..4).map(|k| a[r][k] * b[k][c]).sum();
        }
    }
    out
}

/// View times projection (`LookAtLH`, `PerspectiveFovLH`).
pub fn view_projection(eye: V3, target: V3, aspect: f32, far: f32) -> M4 {
    let (x, y, z) = axes(eye, target);
    let view = [
        [x[0], y[0], z[0], 0.0],
        [x[1], y[1], z[1], 0.0],
        [x[2], y[2], z[2], 0.0],
        [-dot(x, eye), -dot(y, eye), -dot(z, eye), 1.0],
    ];
    let h = 1.0 / (FOV_Y / 2.0).tan();
    let q = far / (far - NEAR);
    let projection = [
        [h / aspect, 0.0, 0.0, 0.0],
        [0.0, h, 0.0, 0.0],
        [0.0, 0.0, q, 1.0],
        [0.0, 0.0, -NEAR * q, 0.0],
    ];
    mul(&view, &projection)
}

/// The ray from the eye through the middle of pixel (`x`, `y`) of a `width` x `height` frame: origin and direction.
pub fn ray(eye: V3, target: V3, width: u32, height: u32, x: u32, y: u32) -> (V3, V3) {
    let (right, up, forward) = axes(eye, target);
    let half = (FOV_Y / 2.0).tan();
    let aspect = width as f32 / height.max(1) as f32;
    let sx = (2.0 * (x as f32 + 0.5) / width.max(1) as f32 - 1.0) * half * aspect;
    let sy = (1.0 - 2.0 * (y as f32 + 0.5) / height.max(1) as f32) * half;
    let direction = add(forward, add(scale(right, sx), scale(up, sy)));
    (eye, unit(direction).unwrap_or(forward))
}

/// How far along the ray (`direction` of length 1) it first meets the sphere, when it does in front of the origin.
pub fn hit_sphere(origin: V3, direction: V3, center: V3, radius: f32) -> Option<f32> {
    let to = sub(center, origin);
    let along = dot(to, direction);
    let miss = dot(to, to) - along * along;
    if miss > radius * radius {
        return None;
    }
    let half = (radius * radius - miss).sqrt();
    let near = along - half;
    let t = if near >= 0.0 { near } else { along + half };
    (t >= 0.0).then_some(t)
}

/// What the picture is lit by.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Light {
    pub sky: V3,
    /// Toward the light.
    pub sun_direction: V3,
    pub sun: V3,
    pub ambient: V3,
    /// The map's fog distances times this: 1 as the game draws it; farther for modern and ultra, to see more of the map.
    pub fog_scale: f32,
    /// Fog as the players see it, from the looked-at point; otherwise the whole map shows.
    pub as_players: bool,
    /// How much of the ground facing up is white: snow, or the season's frost.
    pub cover: f32,
    /// Saturation and contrast of the lighting preset.
    pub grade: [f32; 2],
}

/// The fog's start and end: the map's own (`map_fog`, times the preset's scale) as players see it, else far enough
/// that the whole field of side `side` shows.
pub fn fog(light: &Light, map_fog: [f32; 2], side: f32) -> [f32; 2] {
    match light.as_players {
        true => map_fog.map(|d| d * light.fog_scale),
        false => {
            let side = side.max(512.0);
            [side * 1.25, side * 2.0]
        }
    }
}

fn mix(a: V3, b: V3, t: f32) -> V3 {
    add(scale(a, 1.0 - t), scale(b, t))
}

/// A simple day: the sun rises at 6:00 and sets at 18:00; `None` is noon. Modern and ultra are a little brighter, snow
/// a little colder.
pub fn light(look: &Look) -> Light {
    let minute = f32::from(look.minute.unwrap_or(720));
    let angle = (minute / 1440.0 - 0.25) * std::f32::consts::TAU;
    let height = angle.sin();
    let day = ((height + 0.1) / 0.4).clamp(0.0, 1.0);
    let dusk = (1.0 - (height.abs() / 0.25)).clamp(0.0, 1.0);
    let sky = mix([0.03, 0.04, 0.10], [0.52, 0.70, 0.90], day);
    let sky = mix(sky, [0.85, 0.52, 0.32], dusk * 0.6);
    // Ambient plus a full sun peaks near 1.1, as the studio's own ground (0.55 + 0.55 lit): brighter washes the ground out.
    let sun = mix([0.18, 0.22, 0.35], [0.7, 0.66, 0.6], day);
    let sun = mix(sun, [1.0, 0.62, 0.38], dusk * 0.5);
    let mut ambient = mix([0.10, 0.11, 0.18], [0.42, 0.44, 0.48], day);
    if look.lighting != Lighting::Original {
        ambient = scale(ambient, 1.12);
    }
    // shortcut: no evidence of how an original client shows a season was found; it is drawn as frost (before and after)
    // or snow (active) on the ground facing up. Replace with the client's own when its data is known.
    let cover: f32 = match (look.snow, look.season) {
        (true, _) | (_, Season::Active) => 0.85,
        (_, Season::Before | Season::After) => 0.35,
        _ => 0.0,
    };
    let cold = |c: V3| mix(c, [0.85, 0.9, 1.0], 0.25 * cover);
    // The sun's (or by night the moon's) way runs from east (+x) to west, leaning south (-z).
    let toward = [angle.cos(), height.abs().max(0.25), -0.35];
    Light {
        sky: cold(sky),
        sun_direction: unit(toward).unwrap_or([0.0, 1.0, 0.0]),
        sun: cold(sun),
        ambient: cold(ambient),
        fog_scale: match look.lighting {
            Lighting::Original => 1.0,
            Lighting::Modern => 3.0,
            Lighting::Ultra => 6.0,
        },
        as_players: look.as_players,
        cover,
        grade: match look.lighting {
            Lighting::Original => [1.0, 1.0],
            Lighting::Modern => [1.15, 1.08],
            Lighting::Ultra => [1.3, 1.15],
        },
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn apply(v: V3, m: &M4) -> [f32; 4] {
        let v = [v[0], v[1], v[2], 1.0];
        std::array::from_fn(|c| (0..4).map(|k| v[k] * m[k][c]).sum())
    }

    #[test]
    fn the_target_lands_in_the_middle_and_right_is_right() {
        let (eye, target) = ([0.0, 10.0, -20.0], [0.0, 0.0, 0.0]);
        let m = view_projection(eye, target, 1.5, 1000.0);
        let p = apply(target, &m);
        assert!(p[0].abs() < 1e-4 && p[1].abs() < 1e-4, "{p:?}");
        let depth = p[2] / p[3];
        assert!((0.0..1.0).contains(&depth), "{depth}");
        let right = apply([5.0, 0.0, 0.0], &m);
        assert!(right[0] / right[3] > 0.0);
        // Straight down still makes a picture.
        let down = view_projection([0.0, 100.0, 0.0], [0.0, 0.0, 0.0], 1.0, 1000.0);
        assert!(down.iter().flatten().all(|v| v.is_finite()));
    }

    #[test]
    fn a_ray_through_the_middle_meets_what_the_camera_looks_at() {
        let (eye, target) = ([0.0, 0.0, -10.0], [0.0, 0.0, 0.0]);
        let (origin, direction) = ray(eye, target, 100, 100, 50, 50);
        let t = hit_sphere(origin, direction, target, 1.0).unwrap();
        assert!((t - 9.0).abs() < 0.05, "{t}");
        let (origin, direction) = ray(eye, target, 100, 100, 0, 0);
        assert_eq!(hit_sphere(origin, direction, target, 1.0), None);
        // Behind the eye: no hit.
        assert_eq!(
            hit_sphere(origin, [0.0, 0.0, 1.0], [0.0, 0.0, -20.0], 1.0),
            None
        );
    }

    #[test]
    fn noon_is_bright_and_midnight_dark() {
        let at = |minute| {
            light(&Look {
                minute: Some(minute),
                ..Look::default()
            })
        };
        let (noon, night) = (at(720), at(0));
        assert!(noon.sky[2] > night.sky[2] && noon.sun[0] > night.sun[0]);
        assert_eq!(light(&Look::default()), noon);
        assert!(noon.sun_direction[1] > 0.0);
    }
}
