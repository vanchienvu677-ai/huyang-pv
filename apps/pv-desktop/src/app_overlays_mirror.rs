//! 附属件镜像派生核（周向 ±180° / 轴向 L-offset 对称，自 app_overlays.rs 拆出）
//!
//! 全附件变体穷举镜像规则；独立铭牌支架与独立静电接地板同臂镜像（第 2C 批拆分）。

use super::*;
pub(crate) fn derive_mirrored_attachment(
    att: &pv_model::Attachment,
    parent_axial_len_mm: f64,
    mode: AttachmentMirrorMode,
) -> Option<(String, pv_model::AttachmentKind)> {
    use pv_model::AttachmentKind as AK;
    let mut kind = att.kind.clone();
    let flip_deg = |d: &mut f64| *d = (*d + 180.0).rem_euclid(360.0);
    let flip_ax = |ax: &mut f64| -> bool {
        if parent_axial_len_mm <= 1e-6 {
            return false;
        }
        *ax = (parent_axial_len_mm - *ax).max(0.0);
        true
    };

    let applied = match (&mut kind, mode) {
        (
            AK::Nozzle { angle_deg, .. }
            | AK::SightGlass { angle_deg, .. }
            | AK::NameplateAndGround { angle_deg, .. }
            | AK::NameplateBracket { angle_deg, .. }
            | AK::GroundLug { angle_deg, .. }
            | AK::LevelGauge { angle_deg, .. }
            | AK::Handhole { angle_deg, .. }
            | AK::InternalBaffleOrPipe { angle_deg, .. }
            | AK::SafetyReliefDevice { angle_deg, .. }
            | AK::BreatherAndArrestor { angle_deg, .. }
            | AK::DrainAndVentSet { angle_deg, .. }
            | AK::CustomPart { angle_deg, .. }
            | AK::Ladder { angle_deg, .. },
            AttachmentMirrorMode::CircumferentialOpposite,
        ) => {
            flip_deg(angle_deg);
            true
        }
        (
            AK::SupportLug {
                start_angle_deg, ..
            }
            | AK::SupportLeg {
                start_angle_deg, ..
            }
            | AK::LiftingLug {
                start_angle_deg, ..
            }
            | AK::Platform {
                start_angle_deg, ..
            }
            | AK::HelicalStrake {
                start_angle_deg, ..
            }
            | AK::BracketSupport {
                start_angle_deg, ..
            },
            AttachmentMirrorMode::CircumferentialOpposite,
        ) => {
            flip_deg(start_angle_deg);
            true
        }
        (AK::PreWeldClip { azimuths_deg, .. }, AttachmentMirrorMode::CircumferentialOpposite)
            if !azimuths_deg.is_empty() =>
        {
            for az in azimuths_deg {
                flip_deg(az);
            }
            true
        }
        (
            AK::Nozzle {
                axial_offset_mm, ..
            }
            | AK::Saddle {
                axial_offset_mm, ..
            }
            | AK::SupportLug {
                axial_offset_mm, ..
            }
            | AK::SupportLeg {
                axial_offset_mm, ..
            }
            | AK::LiftingLug {
                axial_offset_mm, ..
            }
            | AK::SightGlass {
                axial_offset_mm, ..
            }
            | AK::NameplateAndGround {
                axial_offset_mm, ..
            }
            | AK::NameplateBracket {
                axial_offset_mm, ..
            }
            | AK::GroundLug {
                axial_offset_mm, ..
            }
            | AK::LevelGauge {
                axial_offset_mm, ..
            }
            | AK::Handhole {
                axial_offset_mm, ..
            }
            | AK::InternalBaffleOrPipe {
                axial_offset_mm, ..
            }
            | AK::BracketSupport {
                axial_offset_mm, ..
            }
            | AK::SafetyReliefDevice {
                axial_offset_mm, ..
            }
            | AK::BreatherAndArrestor {
                axial_offset_mm, ..
            }
            | AK::DrainAndVentSet {
                axial_offset_mm, ..
            }
            | AK::CustomPart {
                axial_offset_mm, ..
            },
            AttachmentMirrorMode::AxialOpposite,
        ) => flip_ax(axial_offset_mm),
        _ => false,
    };

    if !applied {
        return None;
    }
    let suffix = match mode {
        AttachmentMirrorMode::CircumferentialOpposite => "_周向镜像",
        AttachmentMirrorMode::AxialOpposite => "_轴向镜像",
    };
    Some((format!("{}{}", att.name, suffix), kind))
}

#[cfg(test)]
mod t4a_overlay_tests {
    use super::*;

    #[test]
    fn flip_main_component_covers_cone_and_equipment_flange() {
        let flange = pv_model::MainComponent {
            id: 11,
            name: "设备法兰1".to_string(),
            material: "16MnIII".to_string(),
            kind: pv_model::MainComponentKind::EquipmentFlange {
                inner_diameter_mm: 1000.0,
                outer_diameter_mm: 1160.0,
                height_mm: 95.0,
                bolt_count: 24,
                facing: "MFM".to_string(),
                pn_mpa: 1.6,
                flipped: false,
            },
            density_kg_m3: 7850.0,
            visual: pv_model::PartVisual::default(),
            mfg: pv_model::MfgStatus::default(),
            attachments: Vec::new(),
        };
        let flange_act = flip_main_component_action(&flange);
        assert!(flange_act.is_some(), "设备法兰应支持翻转方向");
        if let Some((lbl, cmd)) = flange_act {
            assert!(lbl.contains("翻转"));
            assert!(matches!(
                cmd,
                EngineCommand::UpdateMainComponent {
                    kind: pv_model::MainComponentKind::EquipmentFlange { flipped: true, .. },
                    ..
                }
            ));
        }

        let cone = pv_model::MainComponent {
            id: 12,
            name: "异径锥壳".to_string(),
            material: "Q345R".to_string(),
            kind: pv_model::MainComponentKind::Cone {
                d1_mm: 1200.0,
                d2_mm: 800.0,
                thickness_mm: 12.0,
                length_mm: 600.0,
            },
            density_kg_m3: 7850.0,
            visual: pv_model::PartVisual::default(),
            mfg: pv_model::MfgStatus::default(),
            attachments: Vec::new(),
        };
        let cone_act = flip_main_component_action(&cone);
        assert!(cone_act.is_some(), "不等径锥壳应支持两端对调翻转");
        if let Some((_, cmd)) = cone_act {
            assert!(matches!(
                cmd,
                EngineCommand::UpdateMainComponent {
                    kind: pv_model::MainComponentKind::Cone {
                        d1_mm,
                        d2_mm,
                        ..
                    },
                    ..
                } if (d1_mm - 800.0).abs() < 1e-6 && (d2_mm - 1200.0).abs() < 1e-6
            ));
        }
    }

    #[test]
    fn mirror_attachment_supports_circumferential_and_axial() {
        let nozzle = pv_model::Attachment {
            id: 21,
            name: "N1".to_string(),
            material: "20#".to_string(),
            kind: pv_model::AttachmentKind::Nozzle {
                dn_mm: 100.0,
                projection_mm: 750.0,
                wall_thickness_mm: 6.0,
                axial_offset_mm: 400.0,
                angle_deg: 270.0,
                has_repad: false,
                pn_mpa: 1.6,
                is_manhole: false,
                flange_spec: pv_model::NozzleFlangeSpec::default(),
            },
            density_kg_m3: 7850.0,
            visual: pv_model::PartVisual::default(),
            mfg: pv_model::MfgStatus::default(),
        };
        let circ = derive_mirrored_attachment(
            &nozzle,
            2000.0,
            AttachmentMirrorMode::CircumferentialOpposite,
        );
        assert!(circ.is_some(), "管口应支持周向+180°镜像");
        if let Some((circ_name, circ_kind)) = circ {
            assert!(circ_name.contains("周向镜像"));
            assert!(matches!(
                circ_kind,
                pv_model::AttachmentKind::Nozzle {
                    angle_deg,
                    axial_offset_mm,
                    ..
                } if (angle_deg - 90.0).abs() < 1e-6 && (axial_offset_mm - 400.0).abs() < 1e-6
            ));
        }

        let axial =
            derive_mirrored_attachment(&nozzle, 2000.0, AttachmentMirrorMode::AxialOpposite);
        assert!(axial.is_some(), "管口应支持 L - offset 轴向镜像");
        if let Some((ax_name, ax_kind)) = axial {
            assert!(ax_name.contains("轴向镜像"));
            assert!(matches!(
                ax_kind,
                pv_model::AttachmentKind::Nozzle {
                    axial_offset_mm,
                    angle_deg,
                    ..
                } if (axial_offset_mm - 1600.0).abs() < 1e-6 && (angle_deg - 270.0).abs() < 1e-6
            ));
        }
    }
}
