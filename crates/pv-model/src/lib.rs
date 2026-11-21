//! L1 高惠搭积木装配点文档模型（Model + Data）
//!
//! 1:1 对齐 GHPV V2.1 的 `GHPV Document → 装配点(立/卧/斜) → 主构件链 → 附属件寄生树` 结构，
//! 并融合 GHPV View 制造报工状态、湖阳 8 大特种防腐内衬配方及 SolidCraft 检查点/批注能力。

pub mod presets;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// 全局唯一节点标识
pub type NodeId = u64;

/// 工作模式（右上角一键切换）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub enum WorkMode {
    /// GHPV V2.1 建模设计模式
    #[default]
    Design,
    /// GHPV View 智能车间制造报工看板模式（完工构件变绿）
    Workshop,
}

/// 装配点空间姿态（决定主构件链的延伸方向）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
pub enum Orientation {
    /// 立式（沿 +Z 竖直向上生长）
    Vertical,
    /// 卧式（沿 +X 水平向右生长）
    Horizontal,
    /// 任意倾角（倾斜冷凝器 / 沉降罐）
    Tilted {
        /// 方位偏角（度）
        yaw_deg: f64,
        /// 仰角（度）
        pitch_deg: f64,
    },
}

impl Orientation {
    /// 中文标签（1:1 对齐 GHPV 树节点 `装配点1(X:0 Y:0 Z:0 卧)`）
    #[must_use]
    pub fn label(&self) -> String {
        match self {
            Self::Vertical => "立".to_string(),
            Self::Horizontal => "卧".to_string(),
            Self::Tilted { pitch_deg, .. } => format!("斜{pitch_deg:.1}°"),
        }
    }
}

/// 构件外观（1:1 对齐 GHPV 属性栏的 RGBA 0..255 + 显隐）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PartVisual {
    /// 红通道 (0..255)
    pub r: u8,
    /// 绿通道 (0..255)
    pub g: u8,
    /// 蓝通道 (0..255)
    pub b: u8,
    /// 不透明度 Alpha (0..255，壳体设为 110~150 可透视内部管束)
    pub alpha: u8,
    /// 是否显示
    pub visible: bool,
}

impl PartVisual {
    /// 构造不透明颜色
    #[must_use]
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self {
            r,
            g,
            b,
            alpha: 255,
            visible: true,
        }
    }

    /// 构造带透明度的颜色
    #[must_use]
    pub const fn rgba(r: u8, g: u8, b: u8, alpha: u8) -> Self {
        Self {
            r,
            g,
            b,
            alpha,
            visible: true,
        }
    }

    /// 转换为归一化 RGBA 浮点数组
    #[must_use]
    pub fn to_f32_rgba(&self) -> [f32; 4] {
        [
            f32::from(self.r) / 255.0,
            f32::from(self.g) / 255.0,
            f32::from(self.b) / 255.0,
            f32::from(self.alpha) / 255.0,
        ]
    }
}

impl Default for PartVisual {
    fn default() -> Self {
        Self::rgb(96, 165, 220)
    }
}

/// 制造报工状态（对齐 GHPV View 智能车间制造模式）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub enum MfgStage {
    /// 未开工
    #[default]
    NotStarted,
    /// 已下料
    Blanked,
    /// 卷圆/组对中
    Formed,
    /// 焊接完成
    Welded,
    /// 探伤/热处理合格
    Inspected,
    /// 完工入库（3D 模型变翠绿色）
    Completed,
}

impl MfgStage {
    /// 中文名称
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::NotStarted => "未开工",
            Self::Blanked => "已下料",
            Self::Formed => "卷圆组对",
            Self::Welded => "焊接完成",
            Self::Inspected => "探伤合格",
            Self::Completed => "完工（变绿）",
        }
    }

    /// 全部阶段列表
    pub const ALL: [Self; 6] = [
        Self::NotStarted,
        Self::Blanked,
        Self::Formed,
        Self::Welded,
        Self::Inspected,
        Self::Completed,
    ];
}

/// 构件制造报工元数据
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub struct MfgStatus {
    /// 当前工序阶段
    pub stage: MfgStage,
    /// 班组/责任人
    pub operator: String,
    /// 炉批号/检验单号
    pub heat_no: String,
    /// 报工备注
    pub remark: String,
}

/// 湖阳工业 8 大特种防腐内衬类型
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub enum LiningKind {
    /// 无内衬
    #[default]
    None,
    /// 衬四氟（PTFE 板衬 / 紧衬）
    Ptfe,
    /// 衬可熔性聚四氟乙烯（PFA）
    Pfa,
    /// 衬氟化乙丙烯（FEP）
    Fep,
    /// 滚衬聚烯烃（PO）
    Po,
    /// 衬 PP / PE
    PpPe,
    /// 单/双层天然硬胶 / 软胶
    Rubber,
    /// 衬丁基橡胶
    ButylRubber,
    /// 玻璃鳞片胶泥（红线：严禁开通过气孔、免负压试验）
    GlassFlake,
}

impl LiningKind {
    /// 中文说明
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::None => "无内衬",
            Self::Ptfe => "衬四氟 (PTFE)",
            Self::Pfa => "衬 PFA",
            Self::Fep => "衬 FEP",
            Self::Po => "滚衬 PO",
            Self::PpPe => "衬 PP/PE",
            Self::Rubber => "衬天然橡胶",
            Self::ButylRubber => "衬丁基橡胶",
            Self::GlassFlake => "玻璃鳞片胶泥",
        }
    }

    /// 全部选项
    pub const ALL: [Self; 9] = [
        Self::None,
        Self::Ptfe,
        Self::Pfa,
        Self::Fep,
        Self::Po,
        Self::PpPe,
        Self::Rubber,
        Self::ButylRubber,
        Self::GlassFlake,
    ];

    /// 衬里密度（kg/m³）
    #[must_use]
    pub const fn density_kg_m3(self) -> f64 {
        match self {
            Self::None => 0.0,
            Self::Ptfe | Self::Pfa | Self::Fep => 2160.0,
            Self::Po | Self::PpPe => 940.0,
            Self::Rubber | Self::ButylRubber => 1250.0,
            Self::GlassFlake => 1600.0,
        }
    }

    /// 默认参考单价（元/m²，用于实时联动估价）
    #[must_use]
    pub const fn default_price_cny_m2(self) -> f64 {
        match self {
            Self::None => 0.0,
            Self::Ptfe => 420.0,
            Self::Pfa => 850.0,
            Self::Fep => 680.0,
            Self::Po => 135.0,
            Self::PpPe => 160.0,
            Self::Rubber => 240.0,
            Self::ButylRubber => 320.0,
            Self::GlassFlake => 195.0,
        }
    }
}

/// 湖阳特种防腐内衬配方配置
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LiningSpec {
    /// 内衬类型
    pub kind: LiningKind,
    /// 内衬厚度（mm）
    pub thickness_mm: f64,
    /// 电火花检测电压（kV）
    pub spark_test_kv: f64,
    /// 是否开设通气检漏孔（玻璃鳞片强制 false）
    pub vent_hole: bool,
    /// 螺栓是否因翻边衬里自动加长
    pub extend_bolts: bool,
}

impl Default for LiningSpec {
    fn default() -> Self {
        Self {
            kind: LiningKind::None,
            thickness_mm: 0.0,
            spark_test_kv: 0.0,
            vent_hole: false,
            extend_bolts: false,
        }
    }
}

/// 工程设计总参数（1:1 对齐 GHPV View 右侧 `工程参数` 表）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ProjectMeta {
    /// 设备位号（如 `3E-128`、`V-1101`）
    pub equipment_tag: String,
    /// 设备名称
    pub equipment_name: String,
    /// 建设单位 / 客户
    pub client: String,
    /// 设计单位
    pub company_name: String,
    /// 设计规范（如 `GB/T 150`）
    pub design_code: String,
    /// 设计寿命（年）
    pub design_life_years: u32,
    /// 设备类型（如 `GB卧式容器`、`GB固定管板换热器`）
    pub equipment_type: String,
    /// 壳程/主腔设计压力（MPa）
    pub design_pressure_a_mpa: f64,
    /// 管程/夹套设计压力（MPa）
    pub design_pressure_b_mpa: f64,
    /// 壳程/主腔设计温度（℃）
    pub design_temp_a_c: f64,
    /// 管程/夹套设计温度（℃）
    pub design_temp_b_c: f64,
    /// 壳程腐蚀裕量（mm）
    pub corr_allow_a_mm: f64,
    /// 管程腐蚀裕量（mm）
    pub corr_allow_b_mm: f64,
    /// 介质密度（kg/m³）
    pub fluid_density_kg_m3: f64,
    /// 介质名称
    pub medium: String,
    /// 焊缝系数
    pub weld_joint_efficiency: f64,
    /// 自定义扩展属性键值对
    pub extra_params: BTreeMap<String, String>,
}

impl Default for ProjectMeta {
    fn default() -> Self {
        Self {
            equipment_tag: "V-101".to_string(),
            equipment_name: "压力容器".to_string(),
            client: "湖阳工业客户".to_string(),
            company_name: "湖阳工业装备研究院".to_string(),
            design_code: "GB/T 150".to_string(),
            design_life_years: 20,
            equipment_type: "GB立式容器".to_string(),
            design_pressure_a_mpa: 0.6,
            design_pressure_b_mpa: 0.0,
            design_temp_a_c: 100.0,
            design_temp_b_c: 0.0,
            corr_allow_a_mm: 2.0,
            corr_allow_b_mm: 0.0,
            fluid_density_kg_m3: 1000.0,
            medium: "水/工艺介质".to_string(),
            weld_joint_efficiency: 0.85,
            extra_params: BTreeMap::new(),
        }
    }
}

/// 主构件类型（1:1 覆盖 GHPV V2.1 `主构件` Ribbon 与球罐/换热器核心主件）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub enum MainComponentKind {
    /// 圆筒体
    Cylinder {
        /// 内径 Di（mm）
        inner_diameter_mm: f64,
        /// 名义壁厚 δn（mm）
        thickness_mm: f64,
        /// 筒节长度 L（mm）
        length_mm: f64,
    },
    /// 2:1 标准椭圆封头（GB/T 25198-2023）
    EllipticalHead {
        /// 封头内径 Di（mm）
        inner_diameter_mm: f64,
        /// 名义厚度 δn（mm）
        thickness_mm: f64,
        /// 投料厚度（mm）
        blank_thickness_mm: f64,
        /// 最小成形厚度（mm）
        min_formed_thickness_mm: f64,
        /// 直边高度 h（mm）
        straight_flange_mm: f64,
        /// 是否翻转朝向（左/下封头为 true，右/上封头为 false）
        flipped: bool,
        /// 封头标准号
        standard: String,
    },
    /// 锥壳（变径段）
    Cone {
        /// 起始端内径 D1（mm）
        d1_mm: f64,
        /// 终止端内径 D2（mm）
        d2_mm: f64,
        /// 名义壁厚 δn（mm）
        thickness_mm: f64,
        /// 轴向长度 L（mm）
        length_mm: f64,
    },
    /// 设备法兰（含螺栓孔圈与颈部）
    EquipmentFlange {
        /// 公称内径 Di（mm）
        inner_diameter_mm: f64,
        /// 法兰外径 Do（mm）
        outer_diameter_mm: f64,
        /// 法兰总高 H（mm）
        height_mm: f64,
        /// 螺栓数
        bolt_count: u32,
        /// 密封面类型（RF / MFM / TG / RJ）
        facing: String,
        /// 公称压力（MPa）
        pn_mpa: f64,
    },
    /// 垫片（对齐 GHPV 树 `垫片1 / 垫片2`）
    Gasket {
        /// 内径（mm）
        inner_diameter_mm: f64,
        /// 外径（mm）
        outer_diameter_mm: f64,
        /// 厚度（mm）
        thickness_mm: f64,
    },
    /// 固定/浮头管板（对齐 GHPV 树 `固定管板1 / 2`）
    Tubesheet {
        /// 管板外径（mm）
        outer_diameter_mm: f64,
        /// 管板厚度（mm）
        thickness_mm: f64,
        /// 换热管外径（mm）
        tube_od_mm: f64,
        /// 管心距（mm）
        tube_pitch_mm: f64,
        /// 钻孔数量
        hole_count: u32,
    },
    /// 球形储罐球壳（瓜瓣分带示意，对应 V2.1 球罐页签）
    SphereShell {
        /// 球壳内径 Di（mm）
        inner_diameter_mm: f64,
        /// 球壳名义壁厚（mm）
        thickness_mm: f64,
        /// 瓜瓣分带数
        petal_bands: u32,
    },
    /// 平盖封头
    FlatCover {
        /// 外径（mm）
        outer_diameter_mm: f64,
        /// 厚度（mm）
        thickness_mm: f64,
    },
    /// 塔器裙座
    Skirt {
        /// 顶部直径（mm）
        top_diameter_mm: f64,
        /// 底部直径（mm）
        bottom_diameter_mm: f64,
        /// 壁厚（mm）
        thickness_mm: f64,
        /// 高度（mm）
        height_mm: f64,
    },
    /// 立式常压储罐底板（GB 50341 中幅板 + 边缘弓形板）
    TankBottom {
        /// 罐底外径（mm）
        diameter_mm: f64,
        /// 中幅板厚度（mm）
        plate_thickness_mm: f64,
        /// 边缘板厚度（mm）
        annular_ring_thickness_mm: f64,
        /// 罐底坡度（如 0.015）
        slope_ratio: f64,
    },
    /// 立式常压储罐顶盖（GB 50341 自支撑拱顶 / 锥顶）
    TankRoof {
        /// 罐顶内径（mm）
        diameter_mm: f64,
        /// 顶板名义厚度（mm）
        thickness_mm: f64,
        /// 罐顶型式（拱顶 / 锥顶）
        roof_kind: TankRoofKind,
        /// 拱高或锥高（mm）
        rise_height_mm: f64,
    },
}

/// 立式常压储罐顶盖形式
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub enum TankRoofKind {
    /// 自支撑球冠拱顶
    #[default]
    Dome,
    /// 自支撑锥顶
    Cone,
}

impl TankRoofKind {
    /// 中文名称
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Dome => "拱顶",
            Self::Cone => "锥顶",
        }
    }
}

impl MainComponentKind {
    /// 中文元件类型名
    #[must_use]
    pub const fn type_label(&self) -> &'static str {
        match self {
            Self::Cylinder { .. } => "筒体",
            Self::EllipticalHead { .. } => "椭圆封头",
            Self::Cone { .. } => "锥壳",
            Self::EquipmentFlange { .. } => "设备法兰",
            Self::Gasket { .. } => "垫片",
            Self::Tubesheet { .. } => "固定管板",
            Self::SphereShell { .. } => "球壳板",
            Self::FlatCover { .. } => "平盖",
            Self::Skirt { .. } => "裙座",
            Self::TankBottom { .. } => "储罐罐底",
            Self::TankRoof { roof_kind: TankRoofKind::Dome, .. } => "储罐拱顶",
            Self::TankRoof { roof_kind: TankRoofKind::Cone, .. } => "储罐锥顶",
        }
    }

    /// 规格描述文本（1:1 对齐 GHPV 属性栏最后一行 `规格描述`）
    #[must_use]
    pub fn spec_description(&self) -> String {
        match self {
            Self::Cylinder {
                inner_diameter_mm,
                thickness_mm,
                length_mm,
            } => format!("DN{inner_diameter_mm:.0}×{thickness_mm:.0} L={length_mm:.0}"),
            Self::EllipticalHead {
                inner_diameter_mm,
                thickness_mm,
                min_formed_thickness_mm,
                ..
            } => format!(
                "EHA{inner_diameter_mm:.0}×{thickness_mm:.0}({min_formed_thickness_mm:.1})"
            ),
            Self::Cone {
                d1_mm,
                d2_mm,
                thickness_mm,
                length_mm,
            } => format!("CON{d1_mm:.0}/{d2_mm:.0}×{thickness_mm:.0} L={length_mm:.0}"),
            Self::EquipmentFlange {
                inner_diameter_mm,
                pn_mpa,
                facing,
                ..
            } => format!("DN{inner_diameter_mm:.0} PN{pn_mpa:.1} {facing}"),
            Self::Gasket {
                inner_diameter_mm,
                outer_diameter_mm,
                thickness_mm,
            } => format!("Φ{outer_diameter_mm:.0}/Φ{inner_diameter_mm:.0}×{thickness_mm:.1}"),
            Self::Tubesheet {
                outer_diameter_mm,
                thickness_mm,
                hole_count,
                ..
            } => format!("Φ{outer_diameter_mm:.0}×{thickness_mm:.0} ({hole_count}孔)"),
            Self::SphereShell {
                inner_diameter_mm,
                thickness_mm,
                petal_bands,
            } => format!("球罐 Φ{inner_diameter_mm:.0}×{thickness_mm:.0} ({petal_bands}带)"),
            Self::FlatCover {
                outer_diameter_mm,
                thickness_mm,
            } => format!("平盖 Φ{outer_diameter_mm:.0}×{thickness_mm:.0}"),
            Self::Skirt {
                top_diameter_mm,
                thickness_mm,
                height_mm,
                ..
            } => format!("裙座 DN{top_diameter_mm:.0}×{thickness_mm:.0} H={height_mm:.0}"),
            Self::TankBottom {
                diameter_mm,
                plate_thickness_mm,
                annular_ring_thickness_mm,
                ..
            } => format!("罐底 Φ{diameter_mm:.0} 中幅{plate_thickness_mm:.0}/边缘{annular_ring_thickness_mm:.0}"),
            Self::TankRoof {
                diameter_mm,
                thickness_mm,
                roof_kind,
                rise_height_mm,
            } => format!("{} Φ{diameter_mm:.0}×{thickness_mm:.0} 高{rise_height_mm:.0}", roof_kind.label()),
        }
    }

    /// 沿主轴所占长度（决定下一件主构件自动顺接位置）
    #[must_use]
    pub fn axial_advance_mm(&self) -> f64 {
        match self {
            Self::Cylinder { length_mm, .. } | Self::Cone { length_mm, .. } => *length_mm,
            Self::EllipticalHead {
                inner_diameter_mm,
                straight_flange_mm,
                ..
            } => inner_diameter_mm * 0.25 + straight_flange_mm,
            Self::EquipmentFlange { height_mm, .. } | Self::Skirt { height_mm, .. } => *height_mm,
            Self::Gasket { thickness_mm, .. }
            | Self::Tubesheet { thickness_mm, .. }
            | Self::FlatCover { thickness_mm, .. } => *thickness_mm,
            Self::TankBottom { plate_thickness_mm, .. } => *plate_thickness_mm,
            Self::TankRoof { rise_height_mm, .. } => *rise_height_mm,
            Self::SphereShell {
                inner_diameter_mm, ..
            } => *inner_diameter_mm,
        }
    }

    /// 末端匹配内径（新增主构件时自动继承前件直径）
    #[must_use]
    pub fn end_diameter_mm(&self) -> f64 {
        match self {
            Self::Cylinder {
                inner_diameter_mm, ..
            }
            | Self::EllipticalHead {
                inner_diameter_mm, ..
            }
            | Self::EquipmentFlange {
                inner_diameter_mm, ..
            }
            | Self::Gasket {
                inner_diameter_mm, ..
            }
            | Self::SphereShell {
                inner_diameter_mm, ..
            } => *inner_diameter_mm,
            Self::Cone { d2_mm, .. } => *d2_mm,
            Self::Tubesheet {
                outer_diameter_mm, ..
            }
            | Self::FlatCover {
                outer_diameter_mm, ..
            } => *outer_diameter_mm,
            Self::Skirt {
                top_diameter_mm, ..
            } => *top_diameter_mm,
            Self::TankBottom { diameter_mm, .. } | Self::TankRoof { diameter_mm, .. } => {
                *diameter_mm
            }
        }
    }
}

/// 附属件类型（寄生于父主构件上，父动子随）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub enum AttachmentKind {
    /// 工艺接管 / 人孔（带法兰盘、补强圈与 3D 位号标注）
    Nozzle {
        /// 公称直径 DN（mm）
        dn_mm: f64,
        /// 接管外伸高度（mm，从壳体中心轴算起）
        projection_mm: f64,
        /// 接管壁厚（mm）
        wall_thickness_mm: f64,
        /// 轴向偏移（mm，距父主构件起点）
        axial_offset_mm: f64,
        /// 周向方位角（度，0°=正上方/+Z或+Y，顺时针）
        angle_deg: f64,
        /// 是否带补强圈
        has_repad: bool,
        /// 公称压力（MPa）
        pn_mpa: f64,
        /// 是否为人孔
        is_manhole: bool,
    },
    /// 卧式容器鞍座（双腹板/底板/筋板/垫板）
    Saddle {
        /// 轴向位置（mm，距父主构件起点）
        axial_offset_mm: f64,
        /// 鞍座中心高（mm，容器中心到地脚底板）
        center_height_mm: f64,
        /// 包角（度，常用 120°）
        wrap_angle_deg: f64,
        /// 鞍座宽度（mm）
        width_mm: f64,
    },
    /// 立式耳座（成组均布）
    SupportLug {
        /// 轴向安装高度（mm）
        axial_offset_mm: f64,
        /// 耳座数量（通常 2 / 4）
        count: u32,
        /// 起始方位角（度）
        start_angle_deg: f64,
        /// 是否采用长圆孔（防附塔换热器热膨胀卡死）
        slotted_hole: bool,
    },
    /// 换热器管束阵列（支持固定管板 / U 形管，GPU Instancing 极速渲染与独立抽芯）
    TubeBundle {
        /// 管束类型（固定管板 / U 形管）
        #[serde(default)]
        bundle_kind: TubeBundleKind,
        /// 布管排列形式（30°正三角 / 60°转角三角 / 90°正方 / 45°转角正方）
        #[serde(default)]
        layout_pattern: TubeLayoutPattern,
        /// 换热管外径（mm，如 19 / 25）
        tube_od_mm: f64,
        /// 管心距（mm，如 25 / 32）
        pitch_mm: f64,
        /// 直管段长度（mm）
        length_mm: f64,
        /// 布管限定圆直径（mm）
        outer_limit_dia_mm: f64,
        /// 折流板数量
        baffle_count: u32,
        /// 弓形折流板缺口率（默认 0.25，GB/T 151 常用 0.20~0.35）
        #[serde(default = "default_baffle_cut_ratio")]
        baffle_cut_ratio: f64,
        /// 拉杆数量（默认 6）
        #[serde(default = "default_tie_rod_count")]
        tie_rod_count: u32,
        /// 拉杆直径（mm，默认 12.0）
        #[serde(default = "default_tie_rod_dia_mm")]
        tie_rod_dia_mm: f64,
        /// 管程分程隔板槽道数（0=单管程，1=双管程，2=四管程）
        #[serde(default)]
        pass_partition_lanes: u32,
        /// U 形管最小弯曲半径（mm，GB/T 151-2014 要求 >= 2 * d_o）
        #[serde(default)]
        u_bend_min_radius_mm: f64,
        /// 轴向起点偏移（mm）
        axial_start_mm: f64,
    },
    /// 球罐赤道支柱组
    SphereColumns {
        /// 支柱数量
        count: u32,
        /// 支柱外径（mm）
        column_od_mm: f64,
        /// 支柱底端距球心高度（mm）
        drop_height_mm: f64,
    },
    /// 外加强圈
    StiffeningRing {
        /// 轴向位置（mm）
        axial_offset_mm: f64,
        /// 圈高（mm）
        height_mm: f64,
        /// 圈厚（mm）
        thickness_mm: f64,
    },
    /// 塔器/卧式操作平台（HG/T 21543，含格栅走道、1050mm 护栏与支耳托架）
    Platform {
        /// 平台标高（mm，距父主构件起点）
        elevation_mm: f64,
        /// 起始方位角（度）
        start_angle_deg: f64,
        /// 平台包角（度，如 120°/180°/360°）
        sweep_angle_deg: f64,
        /// 走道净宽（mm，常用 900）
        width_mm: f64,
        /// 护栏高度（mm，常用 1050）
        guardrail_height_mm: f64,
        /// 是否为卧式容器顶部平台
        #[serde(default)]
        is_horizontal_vessel: bool,
    },
    /// 直梯 / 储罐螺旋盘梯（GB 4053.1 / HG/T 21543）
    Ladder {
        /// 起始标高（mm）
        start_elevation_mm: f64,
        /// 终止标高（mm）
        end_elevation_mm: f64,
        /// 安装方位角（度）
        angle_deg: f64,
        /// 梯宽（mm，直梯常用 450，盘梯常用 750）
        width_mm: f64,
        /// 是否为储罐外沿螺旋盘梯
        #[serde(default)]
        is_spiral: bool,
        /// 是否带安全护笼（直梯高 > 3000mm 强制）
        #[serde(default)]
        has_safety_cage: bool,
    },
    /// 球罐/容器外壁预焊件组（保温钉、平台支耳、吊耳等成组沿纬圈布置）
    PreWeldClip {
        /// 沿周向均布数量
        count: u32,
        /// 布置纬度角（度，赤道为 0°，正值偏上、负值偏下）
        latitude_deg: f64,
        /// 预焊件板宽（mm）
        clip_width_mm: f64,
        /// 预焊件板高（mm）
        clip_height_mm: f64,
    },
}

const fn default_baffle_cut_ratio() -> f64 {
    0.25
}

const fn default_tie_rod_count() -> u32 {
    6
}

const fn default_tie_rod_dia_mm() -> f64 {
    12.0
}

/// 换热器管束结构形式
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub enum TubeBundleKind {
    /// 固定管板式直管管束
    #[default]
    FixedTubesheet,
    /// U 形管式可抽芯管束（含 180° 弯管段与中心分程槽道）
    UTube,
}

impl TubeBundleKind {
    /// 中文标签
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::FixedTubesheet => "固定管板管束",
            Self::UTube => "U形管管束",
        }
    }
}

/// GB/T 151 换热管布管排列形式
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub enum TubeLayoutPattern {
    /// 30° 正三角形排列（紧凑，换热面积最大）
    #[default]
    Triangular30,
    /// 60° 转角正三角形排列
    RotatedTriangular60,
    /// 90° 正方形排列（便于机械清洗管间结垢）
    Square90,
    /// 45° 转角正方形排列
    RotatedSquare45,
}

impl TubeLayoutPattern {
    /// 中文标签
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Triangular30 => "30°正三角",
            Self::RotatedTriangular60 => "60°转角三角",
            Self::Square90 => "90°正方形",
            Self::RotatedSquare45 => "45°转角正方",
        }
    }
}

impl AttachmentKind {
    /// 中文类型名称
    #[must_use]
    pub const fn type_label(&self) -> &'static str {
        match self {
            Self::Nozzle { is_manhole: true, .. } => "法兰人孔",
            Self::Nozzle {
                is_manhole: false, ..
            } => "接管法兰",
            Self::Saddle { .. } => "鞍座",
            Self::SupportLug { .. } => "耳座",
            Self::TubeBundle {
                bundle_kind: TubeBundleKind::UTube,
                ..
            } => "U形管管束",
            Self::TubeBundle { .. } => "换热管束",
            Self::SphereColumns { .. } => "球罐支柱",
            Self::StiffeningRing { .. } => "加强圈",
            Self::Platform { is_horizontal_vessel: true, .. } => "卧式平台",
            Self::Platform { is_horizontal_vessel: false, .. } => "塔器平台",
            Self::Ladder { is_spiral: true, .. } => "螺旋盘梯",
            Self::Ladder { is_spiral: false, .. } => "直梯",
            Self::PreWeldClip { .. } => "预焊件组",
        }
    }

    /// 规格描述
    #[must_use]
    pub fn spec_description(&self) -> String {
        match self {
            Self::Nozzle {
                dn_mm,
                pn_mpa,
                angle_deg,
                ..
            } => format!("DN{dn_mm:.0} PN{pn_mpa:.1} @{angle_deg:.0}°"),
            Self::Saddle {
                center_height_mm,
                wrap_angle_deg,
                ..
            } => format!("NB/T 47065.1 H={center_height_mm:.0} {wrap_angle_deg:.0}°"),
            Self::SupportLug {
                count,
                slotted_hole,
                ..
            } => format!(
                "耳座 ×{count} ({})",
                if *slotted_hole { "长圆孔防热胀" } else { "标准圆孔" }
            ),
            Self::TubeBundle {
                bundle_kind,
                layout_pattern,
                tube_od_mm,
                pitch_mm,
                length_mm,
                baffle_count,
                tie_rod_count,
                ..
            } => format!(
                "{}({}) Φ{tube_od_mm:.0}×L{length_mm:.0} P={pitch_mm:.0} {baffle_count}折流板 {tie_rod_count}拉杆",
                bundle_kind.label(),
                layout_pattern.label()
            ),
            Self::SphereColumns {
                count,
                column_od_mm,
                ..
            } => format!("赤道支柱 Φ{column_od_mm:.0} ×{count}"),
            Self::StiffeningRing {
                height_mm,
                thickness_mm,
                ..
            } => format!("加强圈 {height_mm:.0}×{thickness_mm:.0}"),
            Self::Platform {
                elevation_mm,
                sweep_angle_deg,
                width_mm,
                ..
            } => format!("HG/T 21543 EL+{elevation_mm:.0} 宽{width_mm:.0} {sweep_angle_deg:.0}°"),
            Self::Ladder {
                start_elevation_mm,
                end_elevation_mm,
                is_spiral,
                has_safety_cage,
                ..
            } => format!(
                "{} EL{start_elevation_mm:.0}~{end_elevation_mm:.0}{}",
                if *is_spiral { "盘梯" } else { "直梯" },
                if *has_safety_cage { "(带护笼)" } else { "" }
            ),
            Self::PreWeldClip {
                count,
                latitude_deg,
                clip_width_mm,
                clip_height_mm,
            } => format!(
                "预焊件 {clip_width_mm:.0}×{clip_height_mm:.0} ×{count} @{latitude_deg:+.0}°"
            ),
        }
    }
}

/// 寄生附属件节点
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Attachment {
    /// 节点 ID
    pub id: NodeId,
    /// 位号/名称（如 `V1`、`D1`、`C1`、`鞍座1`）
    pub name: String,
    /// 材料牌号
    pub material: String,
    /// 材料密度（kg/m³）
    pub density_kg_m3: f64,
    /// 附属件参数
    pub kind: AttachmentKind,
    /// 颜色与显隐
    pub visual: PartVisual,
    /// 车间制造报工状态
    pub mfg: MfgStatus,
}

/// 主构件节点
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct MainComponent {
    /// 节点 ID
    pub id: NodeId,
    /// 名称（如 `设备法兰1`、`锥壳1`、`筒体2`）
    pub name: String,
    /// 材料牌号
    pub material: String,
    /// 材料密度（kg/m³）
    pub density_kg_m3: f64,
    /// 主构件参数
    pub kind: MainComponentKind,
    /// 颜色与显隐
    pub visual: PartVisual,
    /// 车间制造报工状态
    pub mfg: MfgStatus,
    /// 挂载在此主构件上的全部附属件
    pub attachments: Vec<Attachment>,
}

/// 装配点节点（对应 GHPV 树 `装配点1(X:0 Y:0 Z:0 卧)`）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct AssemblyPoint {
    /// 装配点 ID
    pub id: NodeId,
    /// 名称
    pub name: String,
    /// 起点坐标（mm）
    pub origin_mm: [f64; 3],
    /// 姿态（立/卧/斜）
    pub orientation: Orientation,
    /// 首尾顺接的主构件链
    pub main_chain: Vec<MainComponent>,
}

impl AssemblyPoint {
    /// 树状展示标题
    #[must_use]
    pub fn display_title(&self) -> String {
        format!(
            "{}(X:{:.0} Y:{:.0} Z:{:.0} {})",
            self.name,
            self.origin_mm[0],
            self.origin_mm[1],
            self.origin_mm[2],
            self.orientation.label()
        )
    }
}

/// 三维审图批注便签（借鉴 SolidCraft `note.*` 与 GHPV View 元件记录）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ReviewNote {
    /// 批注 ID
    pub id: u64,
    /// 关联构件 ID（可选）
    pub target_node: Option<NodeId>,
    /// 提出人
    pub author: String,
    /// 批注内容
    pub content: String,
    /// 是否已销项
    pub resolved: bool,
}

/// 命名检查点快照（借鉴 SolidCraft `edit.checkpoint`）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct NamedCheckpoint {
    /// 快照名称
    pub label: String,
    /// 序列化后的装配点 JSON 快照
    pub assemblies_json: String,
}

/// 单台/组合设备顶层文档（对应一个 `.pvdoc` 文件与一个多文档标签页）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PvDocument {
    /// 文档模式版本号
    pub schema_version: u32,
    /// 文件名/标签标题（如 `3E-128.pvdoc`）
    pub title: String,
    /// 是否有未保存修改
    pub dirty: bool,
    /// 当前工作模式（建模设计 vs 车间制造）
    pub work_mode: WorkMode,
    /// 工程设计总参数
    pub meta: ProjectMeta,
    /// 湖阳特种防腐内衬配方
    pub lining: LiningSpec,
    /// 全部装配点列表
    pub assemblies: Vec<AssemblyPoint>,
    /// 3D 审图批注列表
    pub notes: Vec<ReviewNote>,
    /// 命名检查点列表
    pub checkpoints: Vec<NamedCheckpoint>,
    /// 下一个分配的节点 ID
    pub next_node_id: NodeId,
}

impl PvDocument {
    /// 分配新的节点 ID
    pub fn alloc_id(&mut self) -> NodeId {
        let id = self.next_node_id;
        self.next_node_id += 1;
        id
    }

    /// 统计节点总数（对齐 GHPV 左侧树右上角节点计数）
    #[must_use]
    pub fn total_node_count(&self) -> usize {
        let mut count = self.assemblies.len();
        for ap in &self.assemblies {
            count += ap.main_chain.len();
            for mc in &ap.main_chain {
                count += mc.attachments.len();
            }
        }
        count
    }

    /// 统计制造完工率（已完工节点 / 总零部件节点）
    #[must_use]
    pub fn workshop_progress(&self) -> (usize, usize) {
        let mut done = 0usize;
        let mut total = 0usize;
        for ap in &self.assemblies {
            for mc in &ap.main_chain {
                total += 1;
                if mc.mfg.stage == MfgStage::Completed {
                    done += 1;
                }
                for att in &mc.attachments {
                    total += 1;
                    if att.mfg.stage == MfgStage::Completed {
                        done += 1;
                    }
                }
            }
        }
        (done, total)
    }

    /// 按 ID 查找主构件（不可变）
    #[must_use]
    pub fn find_main(&self, id: NodeId) -> Option<&MainComponent> {
        self.assemblies
            .iter()
            .flat_map(|a| a.main_chain.iter())
            .find(|m| m.id == id)
    }

    /// 按 ID 查找主构件（可变）
    pub fn find_main_mut(&mut self, id: NodeId) -> Option<&mut MainComponent> {
        self.assemblies
            .iter_mut()
            .flat_map(|a| a.main_chain.iter_mut())
            .find(|m| m.id == id)
    }

    /// 按 ID 查找附属件（不可变）
    #[must_use]
    pub fn find_attachment(&self, id: NodeId) -> Option<&Attachment> {
        self.assemblies
            .iter()
            .flat_map(|a| a.main_chain.iter())
            .flat_map(|m| m.attachments.iter())
            .find(|att| att.id == id)
    }

    /// 按 ID 查找附属件（可变）
    pub fn find_attachment_mut(&mut self, id: NodeId) -> Option<&mut Attachment> {
        self.assemblies
            .iter_mut()
            .flat_map(|a| a.main_chain.iter_mut())
            .flat_map(|m| m.attachments.iter_mut())
            .find(|att| att.id == id)
    }

    /// 获取任意构件的视觉样式
    #[must_use]
    pub fn get_visual(&self, id: NodeId) -> Option<PartVisual> {
        if let Some(m) = self.find_main(id) {
            return Some(m.visual);
        }
        self.find_attachment(id).map(|a| a.visual)
    }

    /// 修改任意构件的视觉样式
    pub fn set_visual(&mut self, id: NodeId, visual: PartVisual) -> bool {
        if let Some(m) = self.find_main_mut(id) {
            m.visual = visual;
            self.dirty = true;
            return true;
        }
        if let Some(a) = self.find_attachment_mut(id) {
            a.visual = visual;
            self.dirty = true;
            return true;
        }
        false
    }

    /// 设置任意构件的制造报工阶段
    pub fn set_mfg_stage(&mut self, id: NodeId, stage: MfgStage) -> bool {
        if let Some(m) = self.find_main_mut(id) {
            m.mfg.stage = stage;
            self.dirty = true;
            return true;
        }
        if let Some(a) = self.find_attachment_mut(id) {
            a.mfg.stage = stage;
            self.dirty = true;
            return true;
        }
        false
    }

    /// 删除指定构件节点（主构件或附属件）
    pub fn delete_node(&mut self, id: NodeId) -> bool {
        for ap in &mut self.assemblies {
            let before = ap.main_chain.len();
            ap.main_chain.retain(|m| m.id != id);
            if ap.main_chain.len() != before {
                self.dirty = true;
                return true;
            }
            for mc in &mut ap.main_chain {
                let abefore = mc.attachments.len();
                mc.attachments.retain(|a| a.id != id);
                if mc.attachments.len() != abefore {
                    self.dirty = true;
                    return true;
                }
            }
        }
        false
    }
}
