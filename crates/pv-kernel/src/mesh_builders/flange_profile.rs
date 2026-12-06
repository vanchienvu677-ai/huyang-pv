use pv_model::{MainPartExtraMeta, NozzleFlangeSpec};
use pv_standards::{FlangeStandard, FlangeType, StandardsCatalog};

#[allow(dead_code)]
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct FlangeProfile {
    pub flange_od_mm: f64,
    pub thickness_mm: f64,
    pub total_height_mm: f64,
    pub neck_diameter_mm: f64,
    pub neck_wall_mm: f64,
    pub neck_radius_mm: f64,
    pub rf_diameter_mm: f64,
    pub rf_height_mm: f64,
    pub bolt_circle_mm: f64,
    pub bolt_hole_dia_mm: f64,
    pub bolt_count: u32,
    pub bore_mm: f64,
    pub pipe_od_mm: f64,
    pub weld_z_mm: f64,
    pub back_z_mm: f64,
    pub face_z_mm: f64,
}

pub(crate) fn resolve_equipment_flange_record(
    meta: &MainPartExtraMeta,
    pressure_mpa: f64,
    inner_diameter_mm: f64,
) -> Option<pv_standards::VesselFlangeRecord> {
    let flange_type = pv_standards::VesselFlangeType::from_designation(
        &meta.flange_type_label,
        &meta.flange_standard,
    )?;
    StandardsCatalog::select_vessel_flange(flange_type, pressure_mpa, inner_diameter_mm).copied()
}

pub(crate) fn equipment_flange_neck_radii(
    ri: f32,
    ro: f32,
    record: Option<pv_standards::VesselFlangeRecord>,
) -> (f32, f32, f32) {
    let Some(record) = record else {
        return (ri, ro, 0.0);
    };
    match record.neck {
        pv_standards::VesselFlangeNeck::Integral {
            end_wall_mm,
            base_wall_mm,
            fillet_radius_mm,
            ..
        } => (
            ri + end_wall_mm as f32,
            ri + base_wall_mm as f32,
            (record.total_height_h - record.thickness_c).max(f64::from(fillet_radius_mm)) as f32,
        ),
        pv_standards::VesselFlangeNeck::WeldedStub { wall_mm } => {
            let neck_r = ri + wall_mm as f32;
            (neck_r, neck_r, 0.0)
        }
        pv_standards::VesselFlangeNeck::None => (ri, ro, 0.0),
    }
}

pub(crate) fn resolve_equipment_flange_profile(
    meta: &MainPartExtraMeta,
    pressure_mpa: f64,
    inner_diameter_mm: f64,
    inner_radius_mm: f32,
    outer_radius_mm: f32,
) -> (Option<pv_standards::VesselFlangeRecord>, (f32, f32, f32)) {
    let record = resolve_equipment_flange_record(meta, pressure_mpa, inner_diameter_mm);
    let neck = equipment_flange_neck_radii(inner_radius_mm, outer_radius_mm, record);
    (record, neck)
}

pub(crate) fn resolve_flange_profile(
    spec: &NozzleFlangeSpec,
    pn_mpa: f64,
    dn_mm: f64,
    pipe_id_mm: f64,
    pipe_od_mm: f64,
    face_z_mm: f64,
) -> Option<FlangeProfile> {
    let standard = FlangeStandard::from_standard_name(&spec.standard, spec.is_class_series())?;
    let flange_type = FlangeType::from_code(&spec.flange_type)?;
    let pressure = if spec.is_class_series() {
        f64::from(spec.class_rating?)
    } else {
        pn_mpa * 10.0
    };
    let record = StandardsCatalog::find_flange(standard, flange_type, pressure, dn_mm)?;
    let rf_height = record.rf_height.unwrap_or(0.0).max(0.0);
    let thickness = record.flange_thickness.max(1.0);
    let height = record.total_height.unwrap_or(thickness).max(thickness);
    let neck_diameter = record.neck_diameter.unwrap_or(pipe_od_mm).max(pipe_od_mm);
    let series_od = if spec.effective_pipe_series() == pv_standards::PipeSeries::SeriesB {
        record.pipe_od_b.or(record.pipe_od).unwrap_or(pipe_od_mm)
    } else {
        record.pipe_od.or(record.pipe_od_b).unwrap_or(pipe_od_mm)
    };
    let bore = record.bore_b.or(record.bore_a).unwrap_or(pipe_id_mm);
    Some(FlangeProfile {
        flange_od_mm: record.flange_od,
        thickness_mm: thickness,
        total_height_mm: height,
        neck_diameter_mm: neck_diameter,
        neck_wall_mm: record.neck_wall_s.unwrap_or(pipe_od_mm - bore).max(0.0),
        neck_radius_mm: record.neck_radius_r.unwrap_or(0.0).max(0.0),
        rf_diameter_mm: record.rf_diameter.unwrap_or(record.flange_od).max(0.0),
        rf_height_mm: rf_height,
        bolt_circle_mm: record.bolt_circle,
        bolt_hole_dia_mm: record.bolt_hole_dia,
        bolt_count: record.bolt_count,
        bore_mm: bore,
        pipe_od_mm: series_od,
        weld_z_mm: face_z_mm - height,
        back_z_mm: face_z_mm - thickness,
        face_z_mm,
    })
}
