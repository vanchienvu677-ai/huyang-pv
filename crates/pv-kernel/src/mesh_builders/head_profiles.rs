//! Shared meridional contours for head meshes and normal-offset cladding.

use pv_model::SphericalHeadKind;

pub(crate) struct EllipticalHeadProfileSpec {
    pub inner_radius: f32,
    pub thickness: f32,
    pub straight_height: f32,
    pub meridional_segments: usize,
    pub polar_hole_radius: f32,
}

pub(crate) struct DishedHeadProfileSpec {
    pub head_kind: SphericalHeadKind,
    pub inner_radius: f32,
    pub thickness: f32,
    pub dome_height: f32,
    pub crown_radius: f32,
    pub knuckle_radius: f32,
    pub straight_height: f32,
    pub meridional_segments: usize,
    pub polar_hole_radius: f32,
}

pub(crate) struct HeadProfiles {
    pub outer: Vec<(f32, f32)>,
    pub inner: Vec<(f32, f32)>,
    pub total_height: f32,
    pub polar_hole_radius: f32,
}

pub(crate) fn elliptical_head_profiles(spec: EllipticalHeadProfileSpec) -> HeadProfiles {
    let segments = crate::scale_meridional_segs(spec.meridional_segments);
    let inner_radius = spec.inner_radius;
    let outer_radius = inner_radius + spec.thickness;
    let outer_dome_height = outer_radius * 0.5;
    let inner_dome_height = inner_radius * 0.5;
    let total_height = outer_dome_height + spec.straight_height;
    let has_hole = spec.polar_hole_radius > 2.0;
    let hole_radius = if has_hole {
        spec.polar_hole_radius.min(inner_radius * 0.82)
    } else {
        0.0
    };
    let outer_max_phi = if has_hole {
        (hole_radius / outer_radius).clamp(0.0, 0.98).acos()
    } else {
        std::f32::consts::FRAC_PI_2
    };
    let inner_max_phi = if has_hole {
        (hole_radius / inner_radius).clamp(0.0, 0.98).acos()
    } else {
        std::f32::consts::FRAC_PI_2
    };
    let mut outer = Vec::with_capacity(segments + 3);
    let mut inner = Vec::with_capacity(segments + 3);
    outer.push((outer_radius, 0.0));
    outer.push((outer_radius, spec.straight_height));
    inner.push((inner_radius, 0.0));
    inner.push((inner_radius, spec.straight_height));
    for index in 1..=segments {
        let fraction = index as f32 / segments as f32;
        let outer_phi = fraction * outer_max_phi;
        let inner_phi = fraction * inner_max_phi;
        outer.push((
            outer_radius * outer_phi.cos(),
            spec.straight_height + outer_dome_height * outer_phi.sin(),
        ));
        inner.push((
            inner_radius * inner_phi.cos(),
            spec.straight_height + inner_dome_height * inner_phi.sin(),
        ));
    }
    HeadProfiles {
        outer,
        inner,
        total_height,
        polar_hole_radius: hole_radius,
    }
}

pub(crate) fn dished_head_profiles(spec: DishedHeadProfileSpec) -> HeadProfiles {
    let segments = crate::scale_meridional_segs(spec.meridional_segments);
    let inner_radius = spec.inner_radius.max(1.0);
    let outer_radius = inner_radius + spec.thickness;
    let inner_height = spec.dome_height.max(inner_radius * 0.12);
    let outer_height = inner_height + spec.thickness;
    let total_height = outer_height + spec.straight_height;
    let has_hole = spec.polar_hole_radius > 2.0;
    let hole_radius = if has_hole {
        spec.polar_hole_radius.min(inner_radius * 0.82)
    } else {
        0.0
    };
    let crown_radius = spec.crown_radius.max(inner_radius * 1.6);
    let knuckle_radius = spec
        .knuckle_radius
        .clamp(inner_radius * 0.12, inner_radius * 0.8);
    let torispherical_dx = (inner_radius - knuckle_radius).max(0.0);
    let torispherical_span = (crown_radius - knuckle_radius).max(torispherical_dx + 1.0);
    let torispherical_center_z = -(torispherical_span * torispherical_span
        - torispherical_dx * torispherical_dx)
        .max(0.0)
        .sqrt();
    let torispherical_tangent = torispherical_dx.atan2((-torispherical_center_z).max(1e-3));
    let knuckle_segments = (segments / 3).max(4);
    let crown_segments = segments.saturating_sub(knuckle_segments).max(6);
    let build_profile = |radius: f32, dome_height: f32, wall_offset: f32| {
        let mut profile = Vec::with_capacity(segments + 6);
        profile.push((radius, 0.0));
        if spec.straight_height > 0.5 {
            profile.push((radius, spec.straight_height));
        }
        let mut append_clipped = |r: f32, z: f32| -> bool {
            if hole_radius > 0.0 && r < hole_radius {
                if let Some(&(previous_r, previous_z)) = profile.last() {
                    let denominator = (previous_r - r).abs();
                    let fraction = if denominator > 1e-5 {
                        ((previous_r - hole_radius) / denominator).clamp(0.0, 1.0)
                    } else {
                        0.5
                    };
                    profile.push((hole_radius, previous_z + (z - previous_z) * fraction));
                }
                true
            } else {
                profile.push((r, z));
                false
            }
        };
        match spec.head_kind {
            SphericalHeadKind::Torispherical => {
                let knuckle_arc = knuckle_radius + wall_offset;
                let crown_arc = crown_radius + wall_offset;
                let theta_max = (std::f32::consts::FRAC_PI_2 - torispherical_tangent).max(1e-3);
                for index in 1..=knuckle_segments {
                    let theta = index as f32 / knuckle_segments as f32 * theta_max;
                    let r = torispherical_dx + knuckle_arc * theta.cos();
                    let z = spec.straight_height + knuckle_arc * theta.sin();
                    if append_clipped(r, z) {
                        return profile;
                    }
                }
                for index in 1..=crown_segments {
                    let alpha =
                        (1.0 - index as f32 / crown_segments as f32) * torispherical_tangent;
                    let r = crown_arc * alpha.sin();
                    let z = spec.straight_height + torispherical_center_z + crown_arc * alpha.cos();
                    if append_clipped(r, z) {
                        return profile;
                    }
                }
            }
            SphericalHeadKind::Hemispherical => {
                for index in 1..=segments {
                    let fraction = index as f32 / segments as f32;
                    let phi = fraction * std::f32::consts::FRAC_PI_2;
                    if append_clipped(
                        radius * phi.cos(),
                        spec.straight_height + dome_height * phi.sin(),
                    ) {
                        break;
                    }
                }
            }
            SphericalHeadKind::SphericalCap => {
                let cap_radius =
                    (radius * radius + dome_height * dome_height) / (2.0 * dome_height.max(1.0));
                let max_alpha = (radius / cap_radius).clamp(0.05, 1.0).asin();
                for index in 1..=segments {
                    let fraction = index as f32 / segments as f32;
                    let alpha = (1.0 - fraction) * max_alpha;
                    let r = cap_radius * alpha.sin();
                    let z = dome_height - (cap_radius - cap_radius * alpha.cos());
                    if append_clipped(r, spec.straight_height + z) {
                        break;
                    }
                }
            }
        }
        profile
    };

    HeadProfiles {
        outer: build_profile(outer_radius, outer_height, spec.thickness),
        inner: build_profile(inner_radius, inner_height, 0.0),
        total_height,
        polar_hole_radius: hole_radius,
    }
}

/// Offset a sampled outer meridional contour inward by a constant normal distance.
pub(crate) fn offset_profile_inward(profile: &[(f32, f32)], distance: f32) -> Vec<(f32, f32)> {
    let offset = profile
        .iter()
        .enumerate()
        .map(|(index, &(radius, z))| {
            let previous = (0..index)
                .rev()
                .map(|candidate| profile[candidate])
                .find(|point| point.0 != radius || point.1 != z);
            let next = ((index + 1)..profile.len())
                .map(|candidate| profile[candidate])
                .find(|point| point.0 != radius || point.1 != z);
            let tangent = match (previous, next) {
                (Some((previous_r, previous_z)), Some((next_r, next_z))) => {
                    (next_r - previous_r, next_z - previous_z)
                }
                (Some((previous_r, previous_z)), None) => (radius - previous_r, z - previous_z),
                (None, Some((next_r, next_z))) => (next_r - radius, next_z - z),
                (None, None) => (0.0, 1.0),
            };
            let length = tangent.0.hypot(tangent.1).max(1e-6);
            let outward_normal = (tangent.1 / length, -tangent.0 / length);
            (
                radius - distance * outward_normal.0,
                z - distance * outward_normal.1,
            )
        })
        .collect::<Vec<_>>();
    let mut clipped = Vec::with_capacity(offset.len());
    for point in offset {
        if point.0 > 0.0 {
            clipped.push(point);
            continue;
        }
        if let Some(&(previous_radius, previous_z)) = clipped.last()
            && previous_radius > 0.0
        {
            let fraction =
                (previous_radius / (previous_radius - point.0).max(1e-6)).clamp(0.0, 1.0);
            clipped.push((0.0, previous_z + (point.1 - previous_z) * fraction));
        } else if clipped.is_empty() {
            clipped.push((0.0, point.1));
        }
        break;
    }
    clipped
}
