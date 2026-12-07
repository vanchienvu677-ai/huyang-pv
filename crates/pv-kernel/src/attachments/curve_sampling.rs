//! Chord-error sampling shared by helical pipes and their connectors.

use std::f32::consts::TAU;

pub(crate) fn chord_error_for_precision(precision: u8) -> f32 {
    match precision.clamp(1, 5) {
        1 => 2.0,
        2 => 1.0,
        3 => 0.5,
        4 => 0.25,
        _ => 0.1,
    }
}

pub(crate) fn adaptive_arc_steps(
    curvature_radius: f32,
    sweep_angle: f32,
    chord_error_mm: f32,
    minimum_per_turn: usize,
    maximum_steps: usize,
) -> usize {
    let radius = curvature_radius.max(1.0);
    let error = chord_error_mm.clamp(0.01, radius * 0.25);
    let max_angle = 2.0 * (1.0 - error / radius).acos();
    let chord_steps = if max_angle.is_finite() && max_angle > 1.0e-5 {
        (sweep_angle.abs() / max_angle).ceil() as usize
    } else {
        maximum_steps
    };
    let angular_steps = (sweep_angle.abs() / TAU * minimum_per_turn as f32).ceil() as usize;
    chord_steps
        .max(angular_steps)
        .clamp(1, maximum_steps.max(1))
}

#[cfg(test)]
mod tests {
    use super::adaptive_arc_steps;
    use std::f32::consts::TAU;

    #[test]
    fn chord_error_sampling_adds_steps_for_tighter_curvature() {
        let small = adaptive_arc_steps(100.0, TAU, 0.5, 36, 16_384);
        let large = adaptive_arc_steps(2000.0, TAU, 0.5, 36, 16_384);
        assert!(large > small);
        assert!(small >= 36);
    }
}
