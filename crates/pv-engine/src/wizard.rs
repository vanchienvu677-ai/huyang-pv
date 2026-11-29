//! 向导式设备快速建模与批量管口 CSV 解析

use pv_calc::lookup_gb150_material;
use pv_model::{
    AssemblyPoint, Attachment, AttachmentKind, LiningSpec, MainComponent, MainComponentKind,
    MfgStatus, Orientation, PartVisual, ProjectMeta, PvDocument, TubeBundleKind, TubeLayoutPattern,
    WorkMode,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// 向导式建模设备类型（1:1 对齐高惠说明书 4.6 节）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub enum WizardEquipmentType {
    /// 立式压力容器（下封头 + 筒体 + 上封头 + 耳座）
    #[default]
    VerticalVessel,
    /// 卧式压力容器（左封头 + 筒体 + 右封头 + 双鞍座）
    HorizontalVessel,
    /// 塔式容器（裙座 + 下封头 + 多段筒体 + 上封头）
    Tower,
    /// 固定管板换热器 (BEM)
    FixedHeatExchanger,
    /// U 形管换热器 (BEU)
    UTubeHeatExchanger,
}

impl WizardEquipmentType {
    /// 中文名称
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::VerticalVessel => "立式容器",
            Self::HorizontalVessel => "卧式容器",
            Self::Tower => "塔式容器",
            Self::FixedHeatExchanger => "固定管板换热器 (BEM)",
            Self::UTubeHeatExchanger => "U形管换热器 (BEU)",
        }
    }

    /// 全部类型
    pub const ALL: [Self; 5] = [
        Self::VerticalVessel,
        Self::HorizontalVessel,
        Self::Tower,
        Self::FixedHeatExchanger,
        Self::UTubeHeatExchanger,
    ];
}

/// 向导式快速建模参数
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct EquipmentWizardSpec {
    /// 设备类型
    pub equipment_type: WizardEquipmentType,
    /// 设备位号（如 `V-201`、`E-102`、`T-301`）
    pub equipment_tag: String,
    /// 设备名称
    pub equipment_name: String,
    /// 主体材料牌号
    pub material: String,
    /// 主壳体内径 Di（mm）
    pub inner_diameter_mm: f64,
    /// 直筒总长 L（mm）
    pub shell_length_mm: f64,
    /// 主壳体壁厚 δn（mm）
    pub shell_thickness_mm: f64,
    /// 设计压力（MPa）
    pub design_pressure_mpa: f64,
    /// 设计温度（℃）
    pub design_temp_c: f64,
    /// 是否自动附带支座（鞍座/耳座/裙座）
    pub include_supports: bool,
}

impl Default for EquipmentWizardSpec {
    fn default() -> Self {
        Self {
            equipment_type: WizardEquipmentType::HorizontalVessel,
            equipment_tag: "V-201".to_string(),
            equipment_name: "卧式工艺储罐".to_string(),
            material: "Q345R".to_string(),
            inner_diameter_mm: 1600.0,
            shell_length_mm: 4000.0,
            shell_thickness_mm: 14.0,
            design_pressure_mpa: 1.0,
            design_temp_c: 120.0,
            include_supports: true,
        }
    }
}

/// 批量管口导入单行规格（对齐高惠说明书 4.6 节表格一次生成多个管口）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BatchNozzleSpec {
    /// 管口位号（如 `N1` / `M1`）
    pub name: String,
    /// 公称直径 DN（mm）
    pub dn_mm: f64,
    /// 外伸高度（mm，从壳体中心轴算起）
    pub projection_mm: f64,
    /// 接管壁厚（mm）
    pub wall_thickness_mm: f64,
    /// 轴向偏移（mm，距父主构件起点）
    pub axial_offset_mm: f64,
    /// 方位角（度）
    pub angle_deg: f64,
    /// 是否带补强圈
    pub has_repad: bool,
    /// 公称压力（MPa）
    pub pn_mpa: f64,
    /// 是否为人孔
    pub is_manhole: bool,
    /// 材料牌号
    pub material: String,
    /// 管法兰选型规格（标准/型式/密封面/Class等级）
    #[serde(default)]
    pub flange_spec: pv_model::NozzleFlangeSpec,
}

/// 智能解析管口表 CSV / Excel 制表符粘贴文本（自动跳过表头、支持中英文列、兼容 6~13 列）
///
/// 列顺序：`位号, DN, 外伸H, 壁厚, 轴向距, 方位角[, 补强1/0[, PN[, 材料[, 法兰标准[, 型式[, 密封面[, Class]]]]]]]`
#[must_use]
pub fn parse_nozzle_csv_text(
    text: &str,
    default_material: &str,
    default_proj_mm: f64,
) -> Vec<BatchNozzleSpec> {
    let mut out = Vec::new();
    let fallback_mat = if default_material.trim().is_empty() {
        "20#"
    } else {
        default_material.trim()
    };
    for raw_line in text.trim_start_matches('\u{feff}').lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = line.split([',', '\t', ';']).map(str::trim).collect();
        if parts.len() < 2 || parts[0].is_empty() {
            continue;
        }
        // 自动跳过表头行（第 2 列无法解析为数字，如 "DN" / "公称直径"）
        let dn_raw = parts[1];
        let dn_clean = if dn_raw
            .get(..2)
            .is_some_and(|p| p.eq_ignore_ascii_case("dn"))
        {
            dn_raw[2..].trim()
        } else {
            dn_raw
        };
        let Ok(dn) = dn_clean.parse::<f64>() else {
            continue;
        };
        let proj = parts
            .get(2)
            .and_then(|v| v.parse::<f64>().ok())
            .unwrap_or(default_proj_mm);
        let wt = parts
            .get(3)
            .and_then(|v| v.parse::<f64>().ok())
            .unwrap_or(if dn >= 450.0 {
                12.0
            } else if dn >= 200.0 {
                10.0
            } else {
                6.0
            });
        let ax = parts
            .get(4)
            .and_then(|v| v.parse::<f64>().ok())
            .unwrap_or(500.0);
        let ang = parts
            .get(5)
            .and_then(|v| v.parse::<f64>().ok())
            .unwrap_or(0.0);
        let repad = parts.get(6).is_some_and(|v| {
            *v == "1" || *v == "是" || v.eq_ignore_ascii_case("true") || v.eq_ignore_ascii_case("y")
        });
        let pn = parts
            .get(7)
            .and_then(|v| {
                let cleaned = if v.get(..2).is_some_and(|p| p.eq_ignore_ascii_case("pn")) {
                    v[2..].trim()
                } else {
                    *v
                };
                cleaned.parse::<f64>().ok()
            })
            .unwrap_or(1.6);
        let mat = parts
            .get(8)
            .filter(|s| !s.is_empty())
            .map(|s| (*s).to_string())
            .unwrap_or_else(|| fallback_mat.to_string());
        let mut flange_spec = pv_model::NozzleFlangeSpec::default();
        if let Some(std) = parts.get(9).filter(|s| !s.is_empty()) {
            flange_spec.standard = (*std).to_string();
        }
        if let Some(ft) = parts.get(10).filter(|s| !s.is_empty()) {
            flange_spec.flange_type = (*ft).to_string();
        }
        if let Some(fc) = parts.get(11).filter(|s| !s.is_empty()) {
            flange_spec.facing = (*fc).to_string();
        }
        if let Some(cl_raw) = parts.get(12).filter(|s| !s.is_empty()) {
            let cl_clean = cl_raw
                .trim_start_matches(|c: char| !c.is_ascii_digit())
                .trim();
            flange_spec.class_rating = cl_clean.parse::<u32>().ok();
        }
        let tag = parts[0].to_string();
        let is_mh =
            dn >= 450.0 || tag.starts_with('M') || tag.starts_with('m') || tag.contains("人孔");
        out.push(BatchNozzleSpec {
            name: tag,
            dn_mm: dn,
            projection_mm: proj,
            wall_thickness_mm: wt,
            axial_offset_mm: ax,
            angle_deg: ang,
            has_repad: repad || is_mh,
            pn_mpa: pn,
            is_manhole: is_mh,
            material: mat,
            flange_spec,
        });
    }
    out
}

/// 根据向导参数构建完整参数化设备文档（支持立/卧容器、塔器、固定管板/U形管换热器）
pub(crate) fn build_wizard_document(spec: &EquipmentWizardSpec) -> PvDocument {
    let di = spec.inner_diameter_mm.clamp(300.0, 12000.0);
    let len = spec.shell_length_mm.clamp(500.0, 40000.0);
    let thk = spec.shell_thickness_mm.clamp(4.0, 150.0);
    let wizard_density =
        lookup_gb150_material(&spec.material, thk, spec.design_temp_c).density_kg_m3;
    let support_density = lookup_gb150_material("Q235B", 12.0, 20.0).density_kg_m3;
    let tubesheet_density =
        lookup_gb150_material("16MnIII", (thk * 4.5).clamp(45.0, 120.0), 20.0).density_kg_m3;
    let orientation = match spec.equipment_type {
        WizardEquipmentType::VerticalVessel | WizardEquipmentType::Tower => Orientation::Vertical,
        WizardEquipmentType::HorizontalVessel
        | WizardEquipmentType::FixedHeatExchanger
        | WizardEquipmentType::UTubeHeatExchanger => Orientation::Horizontal,
    };
    let is_hx = matches!(
        spec.equipment_type,
        WizardEquipmentType::FixedHeatExchanger | WizardEquipmentType::UTubeHeatExchanger
    );

    let mut doc = PvDocument {
        schema_version: 1,
        title: format!(
            "{}_{}.pvdoc",
            spec.equipment_tag,
            spec.equipment_type.label()
        ),
        dirty: true,
        work_mode: WorkMode::Design,
        meta: ProjectMeta {
            equipment_tag: spec.equipment_tag.clone(),
            equipment_name: spec.equipment_name.clone(),
            equipment_type: spec.equipment_type.label().to_string(),
            design_code: if is_hx {
                "GB/T 150.1~150.4-2024 《压力容器》 / GB/T 151-2014 《热交换器》".to_string()
            } else {
                "GB/T 150.1~150.4-2024 《压力容器》".to_string()
            },
            design_pressure_a_mpa: spec.design_pressure_mpa,
            design_pressure_b_mpa: if is_hx { spec.design_pressure_mpa } else { 0.0 },
            design_temp_a_c: spec.design_temp_c,
            design_temp_b_c: if is_hx { spec.design_temp_c } else { 0.0 },
            ..ProjectMeta::default()
        },
        lining: LiningSpec::default(),
        assemblies: Vec::new(),
        notes: Vec::new(),
        checkpoints: Vec::new(),
        next_node_id: 100,
    };

    let ap_id = doc.alloc_id();
    let mut chain = Vec::new();

    if spec.equipment_type == WizardEquipmentType::Tower && spec.include_supports {
        chain.push(MainComponent {
            id: doc.alloc_id(),
            name: "塔器裙座".to_string(),
            material: spec.material.clone(),
            density_kg_m3: wizard_density,
            kind: MainComponentKind::Skirt {
                top_diameter_mm: di,
                bottom_diameter_mm: di + 160.0,
                thickness_mm: (thk + 2.0).max(12.0),
                height_mm: 2400.0,
                overlap_bottom_head: true,
                base_ring_od_mm: di + 320.0,
                base_ring_thickness_mm: 24.0,
                anchor_bolt_count: 16,
                anchor_bolt_size: "M36".to_string(),
                anchor_bolt_circle_mm: di + 200.0,
                chair_spec: Default::default(),
            },
            visual: PartVisual::rgb(112, 134, 158),
            mfg: MfgStatus::default(),
            attachments: Vec::new(),
        });
    }

    chain.push(MainComponent {
        id: doc.alloc_id(),
        name: if orientation == Orientation::Vertical {
            "下椭圆封头".to_string()
        } else {
            "左椭圆封头".to_string()
        },
        material: spec.material.clone(),
        density_kg_m3: wizard_density,
        kind: MainComponentKind::EllipticalHead {
            inner_diameter_mm: di,
            thickness_mm: thk,
            blank_thickness_mm: thk + 2.0,
            min_formed_thickness_mm: thk * 0.85,
            straight_flange_mm: if di >= 2000.0 { 40.0 } else { 25.0 },
            flipped: true,
            standard: "GB/T 25198-2023 《压力容器封头》".to_string(),
        },
        visual: PartVisual::rgb(78, 152, 218),
        mfg: MfgStatus::default(),
        attachments: Vec::new(),
    });

    if is_hx {
        chain.push(MainComponent {
            id: doc.alloc_id(),
            name: "前管箱筒体".to_string(),
            material: spec.material.clone(),
            density_kg_m3: wizard_density,
            kind: MainComponentKind::Cylinder {
                inner_diameter_mm: di,
                thickness_mm: thk,
                length_mm: (di * 0.55).clamp(400.0, 900.0),
            },
            visual: PartVisual::rgba(86, 178, 218, 190),
            mfg: MfgStatus::default(),
            attachments: Vec::new(),
        });
        chain.push(MainComponent {
            id: doc.alloc_id(),
            name: "主管板1".to_string(),
            material: "16MnIII".to_string(),
            density_kg_m3: tubesheet_density,
            kind: MainComponentKind::Tubesheet {
                outer_diameter_mm: di + 160.0,
                thickness_mm: (thk * 4.5).clamp(45.0, 120.0),
                tube_od_mm: 25.0,
                tube_pitch_mm: 32.0,
                hole_count: ((di / 42.0).powi(2) * 0.72).round().max(36.0) as u32,
            },
            visual: PartVisual::rgb(214, 58, 98),
            mfg: MfgStatus::default(),
            attachments: Vec::new(),
        });
    }

    let mut shell_atts = Vec::new();
    if spec.include_supports {
        match spec.equipment_type {
            WizardEquipmentType::HorizontalVessel
            | WizardEquipmentType::FixedHeatExchanger
            | WizardEquipmentType::UTubeHeatExchanger => {
                let h_center = di * 0.65 + 220.0;
                for (lbl, pos) in [("鞍座1(固定)", len * 0.2), ("鞍座2(滑动)", len * 0.8)] {
                    shell_atts.push(Attachment {
                        id: doc.alloc_id(),
                        name: lbl.to_string(),
                        material: "Q235B".to_string(),
                        density_kg_m3: support_density,
                        kind: AttachmentKind::Saddle {
                            axial_offset_mm: pos,
                            center_height_mm: h_center,
                            wrap_angle_deg: 120.0,
                            width_mm: 240.0,
                            spec: Default::default(),
                        },
                        visual: PartVisual::rgb(138, 184, 52),
                        mfg: MfgStatus::default(),
                    });
                }
            }
            WizardEquipmentType::VerticalVessel => {
                shell_atts.push(Attachment {
                    id: doc.alloc_id(),
                    name: "耳座×4".to_string(),
                    material: "Q235B".to_string(),
                    density_kg_m3: support_density,
                    kind: AttachmentKind::SupportLug {
                        axial_offset_mm: len * 0.55,
                        count: 4,
                        start_angle_deg: 45.0,
                        slotted_hole: true,
                    },
                    visual: PartVisual::rgb(166, 186, 56),
                    mfg: MfgStatus::default(),
                });
            }
            WizardEquipmentType::Tower => {}
        }
    }

    if is_hx {
        let is_u = spec.equipment_type == WizardEquipmentType::UTubeHeatExchanger;
        shell_atts.push(Attachment {
            id: doc.alloc_id(),
            name: if is_u {
                "U形管束".to_string()
            } else {
                "固定管板管束".to_string()
            },
            material: "S30408".to_string(),
            density_kg_m3: 7930.0,
            kind: AttachmentKind::TubeBundle {
                bundle_kind: if is_u {
                    TubeBundleKind::UTube
                } else {
                    TubeBundleKind::FixedTubesheet
                },
                layout_pattern: TubeLayoutPattern::Triangular30,
                tube_od_mm: 25.0,
                tube_wall_thickness_mm: 2.0,
                pitch_mm: 34.0,
                length_mm: if is_u { len * 0.86 } else { len },
                outer_limit_dia_mm: (di - 80.0).max(200.0),
                baffle_count: ((len / 550.0).round() as u32).clamp(3, 18),
                baffle_cut_ratio: 0.25,
                tie_rod_count: 6,
                tie_rod_dia_mm: 12.0,
                pass_partition_lanes: if is_u { 1 } else { 0 },
                u_bend_min_radius_mm: if is_u { 50.0 } else { 0.0 },
                axial_start_mm: 0.0,
                center_exclude_dia_mm: 0.0,
                disabled_tube_indices: Vec::new(),
                tie_rod_tube_indices: Vec::new(),
            },
            visual: PartVisual::rgb(208, 148, 86),
            mfg: MfgStatus::default(),
        });
    }

    chain.push(MainComponent {
        id: doc.alloc_id(),
        name: "主壳体筒体".to_string(),
        material: spec.material.clone(),
        density_kg_m3: wizard_density,
        kind: MainComponentKind::Cylinder {
            inner_diameter_mm: di,
            thickness_mm: thk,
            length_mm: len,
        },
        visual: if is_hx {
            PartVisual::rgba(222, 84, 152, 118)
        } else {
            PartVisual::rgba(82, 178, 224, 215)
        },
        mfg: MfgStatus::default(),
        attachments: shell_atts,
    });

    if spec.equipment_type == WizardEquipmentType::FixedHeatExchanger {
        chain.push(MainComponent {
            id: doc.alloc_id(),
            name: "主管板2".to_string(),
            material: "16MnIII".to_string(),
            density_kg_m3: tubesheet_density,
            kind: MainComponentKind::Tubesheet {
                outer_diameter_mm: di + 160.0,
                thickness_mm: (thk * 4.5).clamp(45.0, 120.0),
                tube_od_mm: 25.0,
                tube_pitch_mm: 32.0,
                hole_count: ((di / 42.0).powi(2) * 0.72).round().max(36.0) as u32,
            },
            visual: PartVisual::rgb(44, 188, 128),
            mfg: MfgStatus::default(),
            attachments: Vec::new(),
        });
        chain.push(MainComponent {
            id: doc.alloc_id(),
            name: "后管箱筒体".to_string(),
            material: spec.material.clone(),
            density_kg_m3: wizard_density,
            kind: MainComponentKind::Cylinder {
                inner_diameter_mm: di,
                thickness_mm: thk,
                length_mm: (di * 0.55).clamp(400.0, 900.0),
            },
            visual: PartVisual::rgba(142, 196, 86, 185),
            mfg: MfgStatus::default(),
            attachments: Vec::new(),
        });
    }

    chain.push(MainComponent {
        id: doc.alloc_id(),
        name: if orientation == Orientation::Vertical {
            "上椭圆封头".to_string()
        } else {
            "右椭圆封头".to_string()
        },
        material: spec.material.clone(),
        density_kg_m3: wizard_density,
        kind: MainComponentKind::EllipticalHead {
            inner_diameter_mm: di,
            thickness_mm: thk,
            blank_thickness_mm: thk + 2.0,
            min_formed_thickness_mm: thk * 0.85,
            straight_flange_mm: if di >= 2000.0 { 40.0 } else { 25.0 },
            flipped: false,
            standard: "GB/T 25198-2023 《压力容器封头》".to_string(),
        },
        visual: PartVisual::rgb(78, 152, 218),
        mfg: MfgStatus::default(),
        attachments: Vec::new(),
    });

    doc.assemblies.push(AssemblyPoint {
        id: ap_id,
        name: "装配点1".to_string(),
        origin_mm: [0.0, 0.0, 0.0],
        orientation,
        custom_frame: None,
        main_chain: chain,
    });
    doc
}
