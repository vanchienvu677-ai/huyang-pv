//! 模块化技术要求拼装引擎（对标 VCAD `jsyq` + `data/techreq/` 8 类条款库）
//!
//! 将原本散落在 DXF 排版层的技术要求上升为 L2 结构化工程条款引擎：
//! - 覆盖 9 大工程分类：`General` / `HeatExchanger` / `Tower` / `StorageTank` / `Component` / `Material` / `Medium` / `Lining` / `ProjectOverride`
//! - 按 `PvDocument` 的设备结构、主材、介质工况、防腐内衬与热处理配置自动筛选并去重
//! - 支持按条款 ID 禁用、追加项目定制条款以及中英双语编号输出，供 GUI 预览、计算书与 DXF 总图共用。

use crate::build_document_lining_card;
use pv_model::{
    AttachmentKind, InternalBaffleKind, LiningKind, MainComponentKind, PvDocument, TubeBundleKind,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// 技术要求条款分类（对齐 VCAD `data/techreq/` 8 大目录 + 项目覆写）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub enum TechReqCategory {
    /// 01 通用制造、焊接、无损检测与铭牌要求
    General,
    /// 02 换热器专有条款（管板、折流板、浮头、U形管、膨胀节）
    HeatExchanger,
    /// 03 塔器专有条款（裙座、铅垂度、塔内件、梯台预焊件）
    Tower,
    /// 04 常压储罐与球罐专有条款
    StorageTank,
    /// 05 零部件专有条款（鞍座、夹套/盘管、搅拌装置、法兰紧固件）
    Component,
    /// 06 介质专有条款（湿 H2S、极/高度危害、易燃易爆气密性）
    Medium,
    /// 07 材料与热处理专有条款（不锈钢酸洗钝化、复合板、低温冲击、PWHT）
    Material,
    /// 08 湖阳特种防腐内衬专有条款
    Lining,
    /// 99 项目定制/覆写条款
    ProjectOverride,
}

impl TechReqCategory {
    /// 分类中文标题
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::General => "通用制造与检验",
            Self::HeatExchanger => "换热器专有要求",
            Self::Tower => "塔器专有要求",
            Self::StorageTank => "储罐/球罐专有要求",
            Self::Component => "零部件专有要求",
            Self::Medium => "介质与试验要求",
            Self::Material => "材料与热处理要求",
            Self::Lining => "特种防腐内衬要求",
            Self::ProjectOverride => "项目定制条款",
        }
    }
}

/// 单条结构化技术要求条款
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TechReqClause {
    /// 稳定条款唯一编码（如 `"GEN-01"`、`"HX-FLOATING-01"`，供项目级覆写/屏蔽）
    pub id: String,
    /// 所属分类
    pub category: TechReqCategory,
    /// 简短条款标题
    pub title: String,
    /// 中文工程正文
    pub text_zh: String,
    /// 英文对照正文
    pub text_en: String,
    /// 对应国家/行业标准依据
    pub standard_ref: String,
    /// 是否为法规/强制红线条款
    pub mandatory: bool,
}

/// 技术要求拼装选项（支持项目级屏蔽与自定义条款追加）
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct TechReqOptions {
    /// 屏蔽的条款编码列表（非强制条款可按项目需要剔除）
    pub disabled_clause_ids: Vec<String>,
    /// 项目附加自定义条款（自动归入 `ProjectOverride`）
    pub custom_clauses: Vec<String>,
    /// 是否强制保留所有条款（忽略 `disabled_clause_ids` 对 `mandatory` 条款的屏蔽）
    pub enforce_mandatory: bool,
}

fn is_stainless_material(mat: &str) -> bool {
    let u = mat.to_ascii_uppercase();
    u.contains("S304")
        || u.contains("S316")
        || u.contains("S321")
        || u.contains("S310")
        || u.contains("S2205")
        || u.contains("304")
        || u.contains("316")
        || u.contains("2205")
        || u.contains("06CR19NI10")
        || u.contains("022CR17NI12MO2")
}

fn is_low_temp_steel(mat: &str) -> bool {
    let u = mat.to_ascii_uppercase();
    u.contains("16MNDR") || u.contains("09MNNIDR") || u.contains("16MNDG") || u.contains("16MND")
}

/// 按 `PvDocument` 自动拼装结构化技术要求条款集
#[must_use]
pub fn assemble_document_tech_reqs(doc: &PvDocument, opts: &TechReqOptions) -> Vec<TechReqClause> {
    let mut clauses: Vec<TechReqClause> = Vec::new();
    let mut push = |c: TechReqClause| {
        if opts.disabled_clause_ids.iter().any(|id| id == &c.id)
            && !(opts.enforce_mandatory && c.mandatory)
        {
            return;
        }
        if !clauses.iter().any(|existing| existing.id == c.id) {
            clauses.push(c);
        }
    };

    // 01 通用制造、焊接、无损检测与铭牌要求
    if doc.meta.design_pressure_a_mpa <= 0.0 && doc.meta.design_pressure_b_mpa <= 0.0 {
        push(TechReqClause {
            id: "GEN-01".to_string(),
            category: TechReqCategory::General,
            title: "常压制造与验收规范".to_string(),
            text_zh: format!(
                "本设备按 {} 制造、检验和验收，制造完毕后进行盛水试漏，保压期间焊缝无渗漏为合格。",
                doc.meta.design_code
            ),
            text_en: format!(
                "Fabrication, inspection and acceptance per {}, followed by water fill leak test.",
                doc.meta.design_code
            ),
            standard_ref: doc.meta.design_code.clone(),
            mandatory: true,
        });
    } else {
        push(TechReqClause {
            id: "GEN-01".to_string(),
            category: TechReqCategory::General,
            title: "压力容器制造与监检规范".to_string(),
            text_zh: format!(
                "本设备按 {} 及 TSG 21-2016 《固定式压力容器安全技术监察规程》 制造、检验和验收。",
                doc.meta.design_code
            ),
            text_en: format!(
                "Fabrication, inspection and acceptance per {} and TSG 21-2016.",
                doc.meta.design_code
            ),
            standard_ref: "GB/T 150-2024 / TSG 21-2016".to_string(),
            mandatory: true,
        });
    }

    push(TechReqClause {
        id: "GEN-02".to_string(),
        category: TechReqCategory::General,
        title: "焊接与无损检测".to_string(),
        text_zh: "焊接按 NB/T 47015-2023 《压力容器焊接规程》 执行，对接接头及接管角焊缝均为全焊透结构；无损检测按 NB/T 47013.2~5（超声检测按 NB/T 47013.3-2023）执行。".to_string(),
        text_en: "Welding per NB/T 47015-2023 with full-penetration butt and nozzle welds; NDT per NB/T 47013.2~5 (UT per NB/T 47013.3-2023).".to_string(),
        standard_ref: "NB/T 47015-2023 / NB/T 47013".to_string(),
        mandatory: true,
    });

    push(TechReqClause {
        id: "GEN-03".to_string(),
        category: TechReqCategory::General,
        title: "图面厚度与铭牌座".to_string(),
        text_zh: "图中标注厚度为名义厚度，封头括弧内为最小成形厚度；铭牌座材料应与相焊壳体材料相同，露出保温层外不少于 25 mm（无保温时高出壳体外表面 75 mm）。".to_string(),
        text_en: "Marked thicknesses are nominal (head minimum formed thickness in parentheses); nameplate bracket matches shell material and extends >=25 mm beyond insulation.".to_string(),
        standard_ref: "GB/T 150.4-2024".to_string(),
        mandatory: false,
    });

    // 扫描整机结构特征
    let mut is_hx = false;
    let mut has_floating_head = false;
    let mut has_u_tube = false;
    let mut has_expansion_joint = false;
    let mut has_pass_partition = false;
    let mut is_tower = false;
    let mut is_tank = false;
    let mut is_sphere = false;
    let mut has_saddle = false;
    let mut has_jacket_or_coil = false;
    let mut has_agitator = false;
    let mut has_equip_flange = false;
    let mut has_stainless = is_stainless_material(&doc.meta.material_preset.shell_plate);
    let mut has_clad = doc.meta.material_preset.shell_plate.contains('+');
    let mut has_low_temp_mat = is_low_temp_steel(&doc.meta.material_preset.shell_plate);

    for ap in &doc.assemblies {
        for mc in &ap.main_chain {
            if is_stainless_material(&mc.material) {
                has_stainless = true;
            }
            if mc.material.contains('+') || doc.get_clad(mc.id).enabled {
                has_clad = true;
            }
            if is_low_temp_steel(&mc.material) {
                has_low_temp_mat = true;
            }
            match &mc.kind {
                MainComponentKind::Tubesheet { .. } => {
                    is_hx = true;
                    if doc.get_main_extra_meta(mc.id).tubesheet_kind == "浮头式" {
                        has_floating_head = true;
                    }
                }
                MainComponentKind::ExpansionJoint { .. } => has_expansion_joint = true,
                MainComponentKind::Skirt { .. } => is_tower = true,
                MainComponentKind::TankBottom { .. } | MainComponentKind::TankRoof { .. } => {
                    is_tank = true;
                }
                MainComponentKind::SphereShell { .. } => is_sphere = true,
                MainComponentKind::EquipmentFlange { .. } => has_equip_flange = true,
                _ => {}
            }
            for att in &mc.attachments {
                if is_stainless_material(&att.material) {
                    has_stainless = true;
                }
                match &att.kind {
                    AttachmentKind::TubeBundle {
                        bundle_kind,
                        pass_partition_lanes,
                        ..
                    } => {
                        is_hx = true;
                        if *pass_partition_lanes > 0 {
                            has_pass_partition = true;
                        }
                        match bundle_kind {
                            TubeBundleKind::UTube => has_u_tube = true,
                            TubeBundleKind::FixedTubesheet => {}
                        }
                    }
                    AttachmentKind::InternalBaffleOrPipe { baffle_kind, .. } => match baffle_kind {
                        InternalBaffleKind::FloatingHeadHookRing => {
                            is_hx = true;
                            has_floating_head = true;
                        }
                        InternalBaffleKind::ChannelPassPartition => {
                            is_hx = true;
                            has_pass_partition = true;
                        }
                        _ => {}
                    },
                    AttachmentKind::TowerInternal { .. } => is_tower = true,
                    AttachmentKind::Saddle { .. } => has_saddle = true,
                    AttachmentKind::ExternalJacketOrCoil { .. } => has_jacket_or_coil = true,
                    AttachmentKind::AgitatorAssembly { .. } => has_agitator = true,
                    _ => {}
                }
            }
        }
    }

    // GB/T 151-2026，第 7、8 章及 9.14（印刷 129~130 / PDF 143~144）。
    let hx_standard = pv_standards::gb151_project_standard(&doc.meta.design_code);
    if is_hx {
        push(TechReqClause {
            id: "HX-01".to_string(),
            category: TechReqCategory::HeatExchanger,
            title: "换热器制造与分级试压".to_string(),
            text_zh: format!(
                "管板管孔、孔桥、折流板尺寸与间距、换热管与管板连接及耐压试验按 {hx_standard} 和设计文件执行。"
            ),
            text_en: format!(
                "Tubesheet holes and ligaments, baffle dimensions and spacing, tube-to-tubesheet joints, and pressure tests shall follow {hx_standard} and the design documents."
            ),
            standard_ref: hx_standard.to_string(),
            mandatory: true,
        });
    }
    if has_floating_head {
        push(TechReqClause {
            id: "HX-FLOATING-01".to_string(),
            category: TechReqCategory::HeatExchanger,
            title: "浮头盖与钩圈试压".to_string(),
            text_zh: format!(
                "浮头式换热器耐压试验顺序和检漏按 {hx_standard} 及设计文件执行，浮头式热交换器用法兰按 GB/T 29465-2023 选用。"
            ),
            text_en: format!(
                "Follow {hx_standard} and the design documents for the floating-head exchanger pressure test sequence and leak checks. Select floating-head exchanger flanges per GB/T 29465-2023."
            ),
            standard_ref: format!("{hx_standard} / GB/T 29465-2023"),
            mandatory: true,
        });
    }
    // GB/T 151-2026 7.6、9.3.3、9.11.5，弯管耐压试验见印刷 120 / PDF 134。
    if has_u_tube {
        push(TechReqClause {
            id: "HX-UTUBE-01".to_string(),
            category: TechReqCategory::HeatExchanger,
            title: "U 形管弯管与热处理".to_string(),
            text_zh: format!(
                "U 形管弯曲半径、弯管质量及成形后热处理按 {hx_standard} 和设计文件执行。弯制后逐根进行耐压试验。"
            ),
            text_en: format!(
                "Follow {hx_standard} and the design documents for U-bend radius, bend quality, and post-forming heat treatment. Pressure-test each tube after bending."
            ),
            standard_ref: hx_standard.to_string(),
            mandatory: true,
        });
    }
    if has_pass_partition {
        push(TechReqClause {
            id: "HX-PASS-01".to_string(),
            category: TechReqCategory::HeatExchanger,
            title: "管箱分程隔板与密封槽".to_string(),
            text_zh: "管箱分程隔板与管箱内壁采用双面连续角焊缝焊牢，隔板密封端面应与管箱法兰密封面平齐并与管板分程隔板槽对中贴合，严禁串程泄漏。".to_string(),
            text_en: "Channel pass partition plate shall be continuously fillet welded on both sides and machined flush with channel flange face to seat cleanly into tubesheet pass groove.".to_string(),
            standard_ref: hx_standard.to_string(),
            mandatory: false,
        });
    }
    if has_expansion_joint {
        push(TechReqClause {
            id: "HX-EXP-01".to_string(),
            category: TechReqCategory::HeatExchanger,
            title: "波形膨胀节制造与运输拉杆".to_string(),
            text_zh: "金属波纹管膨胀节制造、检验与压力试验按 GB/T 16749-2018 执行，出厂运输时应加装临时固定拉杆并涂刷醒目警示色，现场安装就位后拆除。".to_string(),
            text_en: "Metallic bellows expansion joint per GB/T 16749-2018; shipping tie-rods painted in warning color shall be removed after site installation.".to_string(),
            standard_ref: "GB/T 16749-2018".to_string(),
            mandatory: true,
        });
    }

    // 03 塔器专有条款
    if is_tower {
        push(TechReqClause {
            id: "TWR-01".to_string(),
            category: TechReqCategory::Tower,
            title: "塔器铅垂度与裙座基础环".to_string(),
            text_zh: "塔器制造、筒体直线度与铅垂度偏差、裙座基础环平面度及地脚螺栓孔位置度按 NB/T 47041-2014 验收；梯子平台及保温支承圈等预焊件须在耐压试验前焊妥。".to_string(),
            text_en: "Tower straightness, verticality, skirt base ring flatness and anchor bolt tolerances per NB/T 47041-2014; all pre-welded clips shall be welded before hydro-test.".to_string(),
            standard_ref: "NB/T 47041-2014".to_string(),
            mandatory: true,
        });
    }

    // 04 储罐与球罐专有条款
    if is_tank {
        push(TechReqClause {
            id: "TNK-01".to_string(),
            category: TechReqCategory::StorageTank,
            title: "常压储罐罐底检漏与充水试验".to_string(),
            text_zh: "常压储罐罐底全部焊缝采用真空箱法（真空度 >= 53 kPa）检漏，充水试验及基础沉降观测按 GB 50341-2014 执行。".to_string(),
            text_en: "Tank bottom welds shall undergo vacuum box testing (>=53 kPa) and full hydrostatic water test with foundation settlement monitoring per GB 50341-2014.".to_string(),
            standard_ref: "GB 50341-2014".to_string(),
            mandatory: true,
        });
    }
    if is_sphere {
        push(TechReqClause {
            id: "SPH-01".to_string(),
            category: TechReqCategory::StorageTank,
            title: "球形储罐组焊与沉降试验".to_string(),
            text_zh: "球形储罐球壳板压制、现场组焊、100% 无损检测、整体热处理及充水沉降试验按 GB/T 12337-2014 执行。".to_string(),
            text_en: "Spherical tank petal forming, site welding, 100% NDT, PWHT and hydrostatic settlement test per GB/T 12337-2014.".to_string(),
            standard_ref: "GB/T 12337-2014".to_string(),
            mandatory: true,
        });
    }

    // 05 零部件专有条款
    if has_saddle {
        push(TechReqClause {
            id: "CMP-SADDLE-01".to_string(),
            category: TechReqCategory::Component,
            title: "卧式鞍座滑动端安装".to_string(),
            text_zh: "卧式鞍座按 NB/T 47065.1-2018 制造与安装，滑动端地脚螺栓应置于长圆孔中部并留出热膨胀滑动间隙，螺母锁紧后留 1~3 mm 松动余量。".to_string(),
            text_en: "Horizontal saddle supports per NB/T 47065.1-2018; sliding-end anchor bolts centered in slotted holes with thermal expansion clearance.".to_string(),
            standard_ref: "NB/T 47065.1-2018".to_string(),
            mandatory: false,
        });
    }
    if has_jacket_or_coil {
        push(TechReqClause {
            id: "CMP-JACKET-01".to_string(),
            category: TechReqCategory::Component,
            title: "夹套与外半管盘管分级试压".to_string(),
            text_zh: "夹套/外半管盘管结构按 HG/T 20582-2020 制造，须先对内筒进行耐压试验合格后，再焊装外夹套/外盘管并进行夹套侧耐压试验。".to_string(),
            text_en: "Jacket / half-pipe coil per HG/T 20582-2020; inner shell shall pass hydrostatic test before welding jacket/coil.".to_string(),
            standard_ref: "HG/T 20582-2020".to_string(),
            mandatory: true,
        });
    }
    if has_agitator {
        push(TechReqClause {
            id: "CMP-AGIT-01".to_string(),
            category: TechReqCategory::Component,
            title: "机械搅拌装置安装验收".to_string(),
            text_zh: "机械搅拌装置机架安装法兰平面度、搅拌轴径向跳动及空载/水介质试运转按 HG/T 20569-2013 验收。".to_string(),
            text_en: "Agitator mounting flange flatness, shaft runout and no-load/water run-in test per HG/T 20569-2013.".to_string(),
            standard_ref: "HG/T 20569-2013".to_string(),
            mandatory: false,
        });
    }
    if has_equip_flange {
        push(TechReqClause {
            id: "CMP-FLG-01".to_string(),
            category: TechReqCategory::Component,
            title: "设备法兰螺栓对称紧固".to_string(),
            text_zh: "设备法兰密封面严禁划伤，紧固螺栓应涂抹二硫化钼防咬合剂并按十字对称顺序分 3 次均匀上紧至推荐预紧力矩。".to_string(),
            text_en: "Protect flange gasket faces; lubricate studs with MoS2 anti-seize and tighten in 3 criss-cross passes to target torque.".to_string(),
            standard_ref: "NB/T 47020-2012 / NB/T 47027-2012".to_string(),
            mandatory: false,
        });
    }

    // 06 介质专有条款
    let medium_upper = doc.meta.medium.to_ascii_uppercase();
    let media_prop = doc
        .meta
        .extra_params
        .get("介质特性")
        .map(String::as_str)
        .unwrap_or("");
    let is_wet_h2s = medium_upper.contains("H2S")
        || doc.meta.medium.contains("硫化氢")
        || media_prop.contains("硫化氢")
        || media_prop.contains("H2S")
        || media_prop.contains("应力腐蚀");
    if is_wet_h2s {
        push(TechReqClause {
            id: "MED-H2S-01".to_string(),
            category: TechReqCategory::Medium,
            title: "湿硫化氢抗应力腐蚀要求".to_string(),
            text_zh: "湿硫化氢/应力腐蚀工况受压对接焊缝应进行 100% 射线或超声检测，焊缝及热影响区硬度控制 <= 200 HB，并执行焊后消除应力热处理。".to_string(),
            text_en: "Wet H2S / SCC service requires 100% RT/UT on pressure butt welds, weld/HAZ hardness <= 200 HB, and PWHT.".to_string(),
            standard_ref: "GB/T 150.4-2024 / NACE MR0175".to_string(),
            mandatory: true,
        });
    }
    let is_hazardous_or_explosive = (media_prop.contains("极度")
        || media_prop.contains("高度")
        || media_prop.contains("易爆")
        || (media_prop.contains("有毒") && !media_prop.contains("无毒")))
        && !media_prop.contains("无毒不易爆");
    if is_hazardous_or_explosive {
        push(TechReqClause {
            id: "MED-LEAK-01".to_string(),
            category: TechReqCategory::Medium,
            title: "极/高度危害或易爆介质气密性试验".to_string(),
            text_zh: "极度/高度危害或易燃易爆介质容器在耐压试验合格后，须按 TSG 21-2016 及 GB/T 150.4-2024 进行气密性试验，保压期间无泄漏为合格。".to_string(),
            text_en: "Extremely/highly toxic or explosive medium requires airtightness leak test after hydro-test per TSG 21-2016 and GB/T 150.4-2024.".to_string(),
            standard_ref: "TSG 21-2016 / GB/T 150.4-2024".to_string(),
            mandatory: true,
        });
    }

    // 07 材料与热处理专有条款
    if has_stainless {
        push(TechReqClause {
            id: "MAT-SS-01".to_string(),
            category: TechReqCategory::Material,
            title: "不锈钢酸洗钝化与氯离子控制".to_string(),
            text_zh: "奥氏体不锈钢受压元件制造完毕后须进行酸洗钝化及蓝点法游离铁检验，水压试验用水氯离子含量 <= 25 mg/L，试压后应立即排净并吹干。".to_string(),
            text_en: "Austenitic stainless steel parts require pickling, passivation and blue-dot free-iron check; hydro-test water Cl- <= 25 mg/L, drained and dried immediately.".to_string(),
            standard_ref: "GB/T 150.4-2024".to_string(),
            mandatory: true,
        });
    }
    if has_clad {
        push(TechReqClause {
            id: "MAT-CLAD-01".to_string(),
            category: TechReqCategory::Material,
            title: "复合钢板焊接与表面检测".to_string(),
            text_zh: "复合钢板基层、过渡层及复层焊接按 NB/T 47015-2023 执行，耐蚀复层焊缝表面须进行 100% 渗透检测（NB/T 47013.5 I 级合格）。".to_string(),
            text_en: "Clad plate base/transition/clad welding per NB/T 47015-2023; 100% PT (Level I per NB/T 47013.5) on corrosion-resistant clad welds.".to_string(),
            standard_ref: "NB/T 47015-2023 / NB/T 47013.5".to_string(),
            mandatory: true,
        });
    }
    let is_low_temp = doc.meta.design_temp_a_c <= -20.0
        || (doc.meta.design_pressure_b_mpa > 0.0 && doc.meta.design_temp_b_c <= -20.0)
        || has_low_temp_mat;
    if is_low_temp {
        push(TechReqClause {
            id: "MAT-LT-01".to_string(),
            category: TechReqCategory::Material,
            title: "低温夏比冲击与防引弧要求".to_string(),
            text_zh: "低温压力容器受压元件及焊缝按 GB/T 150.4-2024 进行低温夏比冲击试验，焊缝表面应打磨圆滑过渡，严禁在受压件表面随意引弧。".to_string(),
            text_en: "Low-temperature vessel requires Charpy V-notch impact testing per GB/T 150.4-2024; grind welds smooth and prohibit stray arc strikes.".to_string(),
            standard_ref: "GB/T 150.4-2024".to_string(),
            mandatory: true,
        });
    }
    if let Some(pwht) = doc.meta.extra_params.get("焊后热处理") {
        let trimmed = pwht.trim();
        if !trimmed.is_empty() && !trimmed.contains("不需要") && !trimmed.contains("无") {
            push(TechReqClause {
                id: "MAT-PWHT-01".to_string(),
                category: TechReqCategory::Material,
                title: "焊后消除应力热处理".to_string(),
                text_zh: format!(
                    "设备按 {trimmed} 执行焊后消除应力热处理（PWHT），所有受压件及预焊件须在热处理前焊妥，热处理后严禁在受压元件上施焊。"
                ),
                text_en: format!(
                    "Perform post-weld heat treatment ({trimmed}) after all pressure and attachment welding is complete; no welding permitted after PWHT."
                ),
                standard_ref: "GB/T 150.4-2024".to_string(),
                mandatory: true,
            });
        }
    }

    // 08 湖阳特种防腐内衬专有条款
    if let Some(card) = build_document_lining_card(doc) {
        push(TechReqClause {
            id: "LIN-STEEL-01".to_string(),
            category: TechReqCategory::Lining,
            title: "衬里钢壳预处理".to_string(),
            text_zh: format!(
                "防腐内衬钢壳预处理按 HG/T 20678-2023 执行，采用 {}，内焊缝打磨余高 <= {:.1} mm，基体转角 R >= {:.0} mm。",
                card.lining_system_category,
                card.surface_prep_gate.max_weld_reinforcement_mm,
                card.surface_prep_gate.min_internal_corner_radius_r_mm
            ),
            text_en: format!(
                "Lined steel shell surface prep per HG/T 20678-2023 ({}): internal weld reinforcement <= {:.1} mm, corner radius R >= {:.0} mm.",
                card.lining_system_category,
                card.surface_prep_gate.max_weld_reinforcement_mm,
                card.surface_prep_gate.min_internal_corner_radius_r_mm
            ),
            standard_ref: "HG/T 20678-2023".to_string(),
            mandatory: true,
        });

        match doc.lining.kind {
            LiningKind::GlassFlake => {
                push(TechReqClause {
                    id: "LIN-GF-01".to_string(),
                    category: TechReqCategory::Lining,
                    title: "玻璃鳞片禁开气孔红线".to_string(),
                    text_zh: "玻璃鳞片胶泥内衬严禁在壳体开设通气检漏孔，免除抽真空负压试验。".to_string(),
                    text_en: "Glass-flake lining prohibits vent holes in the steel shell and is exempt from vacuum testing.".to_string(),
                    standard_ref: "HG/T 20678-2023".to_string(),
                    mandatory: true,
                });
            }
            LiningKind::Rubber | LiningKind::ButylRubber => {
                push(TechReqClause {
                    id: "LIN-RUB-01".to_string(),
                    category: TechReqCategory::Lining,
                    title: "橡胶衬里验收".to_string(),
                    text_zh: "橡胶衬里硫化、电火花检验、邵氏硬度及粘结强度验收按 HG/T 20677-2013 执行。".to_string(),
                    text_en: "Rubber lining vulcanization, spark test, Shore hardness and bond strength per HG/T 20677-2013.".to_string(),
                    standard_ref: "HG/T 20677-2013".to_string(),
                    mandatory: true,
                });
            }
            LiningKind::Ptfe
            | LiningKind::Pfa
            | LiningKind::Fep
            | LiningKind::Po
            | LiningKind::PpPe => {
                push(TechReqClause {
                    id: "LIN-FP-01".to_string(),
                    category: TechReqCategory::Lining,
                    title: "氟塑料/聚烯烃衬里验收".to_string(),
                    text_zh: "塑料/氟塑料衬里制造与成品电火花、耐温及耐负压检验按 HG/T 4088-2024、HG/T 4089~4092-2022 及 GB/T 23711.1~7-2019 对应条款执行。".to_string(),
                    text_en: "Fluoropolymer / polyolefin lining fabrication, spark test and vacuum test per HG/T 4088-2024 and GB/T 23711.1~7-2019.".to_string(),
                    standard_ref: "HG/T 4088-2024 / GB/T 23711".to_string(),
                    mandatory: true,
                });
                if doc.lining.vent_hole {
                    push(TechReqClause {
                        id: "LIN-VENT-01".to_string(),
                        category: TechReqCategory::Lining,
                        title: "衬里检漏通气孔".to_string(),
                        text_zh: "本设备选配衬里检漏通气孔（衬塑管件按 HG/T 20538-2016 要求），在指定位置开设 Φ6 通气孔，涂装时严禁封堵。".to_string(),
                        text_en: "Equipped with Phi-6 lining leak-detection vent holes (per HG/T 20538-2016); do not plug during painting.".to_string(),
                        standard_ref: "HG/T 20538-2016".to_string(),
                        mandatory: false,
                    });
                }
            }
            LiningKind::None => {}
        }
    }

    // 涂装、包装与运输
    if let Some(paint_std) = doc.meta.extra_params.get("油漆包装运输") {
        let trimmed = paint_std.trim();
        if !trimmed.is_empty() {
            push(TechReqClause {
                id: "GEN-PAINT-01".to_string(),
                category: TechReqCategory::General,
                title: "涂装、包装与运输".to_string(),
                text_zh: format!("设备表面除锈涂装、管口封堵、包装与运输按 {trimmed} 执行。"),
                text_en: format!(
                    "Surface preparation, painting, nozzle blinding, packing and shipping per {trimmed}."
                ),
                standard_ref: trimmed.to_string(),
                mandatory: false,
            });
        }
    }

    // 99 项目定制条款
    for (idx, text) in opts.custom_clauses.iter().enumerate() {
        let trimmed = text.trim();
        if !trimmed.is_empty() {
            push(TechReqClause {
                id: format!("PRJ-{:02}", idx + 1),
                category: TechReqCategory::ProjectOverride,
                title: format!("项目定制条款 {}", idx + 1),
                text_zh: trimmed.to_string(),
                text_en: trimmed.to_string(),
                standard_ref: "项目技术协议".to_string(),
                mandatory: false,
            });
        }
    }

    clauses
}

/// 将结构化条款列表格式化为连续编号的图纸/计算书文本行
#[must_use]
pub fn format_tech_reqs_numbered(clauses: &[TechReqClause], bilingual: bool) -> Vec<String> {
    clauses
        .iter()
        .enumerate()
        .map(|(i, c)| {
            if bilingual {
                format!("{}. {} ({})", i + 1, c.text_zh, c.text_en)
            } else {
                format!("{}. {}", i + 1, c.text_zh)
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use pv_model::presets;

    #[test]
    fn assembler_matches_heat_exchanger_tower_and_ptfe_presets() {
        let hx = presets::preset_3e_128_kettle_exchanger();
        let hx_clauses = assemble_document_tech_reqs(&hx, &TechReqOptions::default());
        assert!(hx_clauses.iter().any(|c| c.id == "HX-01"));
        assert!(hx_clauses.iter().any(|c| c.id == "CMP-SADDLE-01"));

        let tower = presets::preset_y101_spray_tower();
        let twr_clauses = assemble_document_tech_reqs(&tower, &TechReqOptions::default());
        assert!(twr_clauses.iter().any(|c| c.id == "TWR-01"));

        let ptfe = presets::preset_v1101_vertical_ptfe_tank();
        let ptfe_clauses = assemble_document_tech_reqs(&ptfe, &TechReqOptions::default());
        assert!(ptfe_clauses.iter().any(|c| c.id == "LIN-STEEL-01"));
        assert!(ptfe_clauses.iter().any(|c| c.id == "LIN-FP-01"));
    }

    #[test]
    fn assembler_respects_project_overrides_and_mandatory_guard() {
        let doc = presets::preset_v1101_vertical_ptfe_tank();
        let opts = TechReqOptions {
            disabled_clause_ids: vec!["GEN-01".to_string(), "GEN-03".to_string()],
            custom_clauses: vec!["业主现场复检要求：所有管口加装不锈钢盲板。".to_string()],
            enforce_mandatory: true,
        };
        let clauses = assemble_document_tech_reqs(&doc, &opts);
        // GEN-01 为 mandatory，enforce_mandatory=true 时不可被屏蔽
        assert!(clauses.iter().any(|c| c.id == "GEN-01"));
        // GEN-03 非 mandatory，应被屏蔽
        assert!(!clauses.iter().any(|c| c.id == "GEN-03"));
        // 项目定制条款应追加在末尾
        assert!(clauses.iter().any(|c| c.id == "PRJ-01"));

        let numbered = format_tech_reqs_numbered(&clauses, false);
        assert!(numbered.first().is_some_and(|s| s.starts_with("1. ")));
    }
}
