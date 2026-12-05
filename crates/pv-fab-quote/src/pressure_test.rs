//! CAPP 与报价共用的 A/B 腔耐压试验判定。

use pv_calc::{
    PressureTestBasis, PressureTestEngine, PressureTestResult, document_max_level_mm,
    lookup_gb150_material,
};
use pv_model::{AttachmentKind, MainComponentKind, PvDocument};

const ATMOSPHERIC_EPSILON_MPA: f64 = 1e-6;

pub(crate) enum ChamberPressureTest {
    Atmospheric,
    InvalidPressure,
    Required(Option<PressureTestResult>),
}

impl ChamberPressureTest {
    fn evaluate(
        pressure_mpa: f64,
        temp_c: f64,
        material: Option<(&str, f64)>,
        basis: PressureTestBasis,
        liquid_column_mm: f64,
    ) -> Self {
        if !pressure_mpa.is_finite() {
            return Self::InvalidPressure;
        }
        if pressure_mpa.abs() <= ATMOSPHERIC_EPSILON_MPA {
            return Self::Atmospheric;
        }
        let (sigma_t, sigma_20) = if pressure_mpa < 0.0 {
            // 外压试验仅使用设计外压绝对值，计算引擎不取材料应力比。
            (0.0, 0.0)
        } else {
            let Some((grade, thickness_mm)) = material else {
                return Self::Required(None);
            };
            let query = lookup_gb150_material(grade, thickness_mm, temp_c);
            if !query.exact_match
                || query.range_violation.is_some()
                || query.sigma_t_mpa <= 0.0
                || query.sigma_20_mpa <= 0.0
            {
                return Self::Required(None);
            }
            (query.sigma_t_mpa, query.sigma_20_mpa)
        };
        Self::Required(Some(PressureTestEngine::calculate_with_static_head(
            pressure_mpa,
            sigma_t,
            sigma_20,
            basis,
            liquid_column_mm,
            1000.0,
        )))
    }

    pub(crate) const fn requires_test(&self) -> bool {
        matches!(self, Self::Required(_))
    }

    pub(crate) const fn gap(&self) -> Option<&'static str> {
        match self {
            Self::InvalidPressure => Some("设计压力须为有限数值"),
            Self::Required(None) => Some("主材牌号、厚度或设计温度的许用应力比待核定"),
            Self::Atmospheric | Self::Required(Some(_)) => None,
        }
    }
}

pub(crate) struct PressureTestPlan {
    pub(crate) a: ChamberPressureTest,
    pub(crate) b: Option<ChamberPressureTest>,
}

impl PressureTestPlan {
    pub(crate) fn evaluate(doc: &PvDocument) -> Self {
        let mut fallback_shell = None;
        let mut chamber_a_shell = None;
        let mut chamber_b_shell = None;
        for mc in doc.assemblies.iter().flat_map(|ap| &ap.main_chain) {
            let thickness = match mc.kind {
                MainComponentKind::Cylinder { thickness_mm, .. }
                | MainComponentKind::EllipticalHead { thickness_mm, .. }
                | MainComponentKind::SphericalDishedHead { thickness_mm, .. }
                | MainComponentKind::SphereShell { thickness_mm, .. }
                | MainComponentKind::Cone { thickness_mm, .. } => Some(thickness_mm),
                _ => None,
            };
            if let Some(thickness) = thickness {
                let candidate = (mc.material.as_str(), thickness);
                fallback_shell.get_or_insert(candidate);
                if mc.name.contains("壳程") || mc.name.contains("夹套") {
                    chamber_b_shell.get_or_insert(candidate);
                } else {
                    chamber_a_shell.get_or_insert(candidate);
                }
            }
            for att in &mc.attachments {
                if let AttachmentKind::ExternalJacketOrCoil {
                    wall_thickness_mm, ..
                } = att.kind
                {
                    chamber_b_shell
                        .get_or_insert((att.material.as_str(), wall_thickness_mm.max(4.0)));
                }
            }
        }
        let a_material = chamber_a_shell.or(fallback_shell);
        let b_material = chamber_b_shell.or(a_material);
        let b_pressure = doc.meta.design_pressure_b_mpa;
        Self {
            a: ChamberPressureTest::evaluate(
                doc.meta.design_pressure_a_mpa,
                doc.meta.design_temp_a_c,
                a_material,
                PressureTestBasis::GbT150Vessel,
                document_max_level_mm(doc),
            ),
            b: (!b_pressure.is_finite() || b_pressure.abs() > ATMOSPHERIC_EPSILON_MPA).then(|| {
                ChamberPressureTest::evaluate(
                    b_pressure,
                    doc.meta.design_temp_b_c,
                    b_material,
                    PressureTestEngine::infer_basis(&doc.meta.equipment_name),
                    0.0,
                )
            }),
        }
    }
}
