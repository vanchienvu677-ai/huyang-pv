use std::collections::HashMap;
use std::sync::LazyLock;

use crate::accessories::{
    ALL_STANDARD_CITATIONS, DemisterStandardRecord, EarLugSupportRecord,
    ExpansionJointStandardRecord, LegSupportRecord, LiftingLugRecord, SightGlassRecord,
    SpLugDetailRecord, StandardCitation, StudBoltCalcResult, calc_nbt47027_stud, find_demister,
    find_ear_lug_support, find_expansion_joint, find_leg_support, find_lifting_lug,
    find_sight_glass, find_sp_lug_detail,
};
use crate::component_tables::{
    ManholeHandholeRecord, ReinforcingPadRecord, find_handhole, find_manhole_handhole,
    find_manhole_handhole_exact, find_reinforcing_pad, handhole_series_standard,
    select_handhole_series,
};
use crate::fasteners::{
    AnchorBoltSpec, FlangeBoltSetSpec, HexNutWasherSpec, find_anchor_bolt, find_flange_bolt_set,
    find_hex_nut_washer, round_hgt20613_stud_length_mm, stud_length_for_facing_mm,
};
use crate::flange::{
    FlangeIndexKey, FlangeStandard, FlangeType, PressureDesignation, UnifiedFlangeRecord,
    load_all_flanges_with_count,
};
use crate::flange_compat::{
    AliasedFlangeLookup, FlangeStandardAlias, find_flange_by_alias, find_flange_by_standard_name,
};
use crate::forging::parser::load_all_forgings;
use crate::forging::types::{ForgingIndexKey, ForgingNeckSpec};
use crate::groove_tables::{
    Gb985GrooveRecord, Gb985RecommendedGeometry, find_gb985_groove_record, recommend_gb985_geometry,
};
use crate::head::tables::{
    HEAD_DN_LIST, compute_eha_spec, compute_hha_spec, compute_sdh_spec, compute_tha_spec,
};
use crate::head::types::{HeadSpecRecord, HeadStandardType};
use crate::instrumentation_safety::{
    BreatherArrestorRecord, LevelGaugeStandardRecord, RuptureDiscStandardRecord,
    SafetyValveStandardRecord, TankHatchRecord, find_breather_arrestor, find_level_gauge,
    find_rupture_disc, find_safety_valve, find_tank_hatch,
};
use crate::lining_parts::{
    LiningFlangeSpec, VentHoleBossSpec, calc_lined_bolt_length_mm, find_lining_flange_spec,
    find_vent_hole_boss,
};
use crate::lug_details::{
    ApLugDetailRecord, AxLugDetailRecord, PlateLugDetailRecord, find_ap_lug_detail,
    find_ax_lug_detail, find_hp_lug_detail, find_tp_lug_detail,
};
use crate::pipe_fittings::{
    Elbow45Spec, ForgedFittingKind, ForgedFittingSpec, PipeCapSpec, ReducerSpec, TeeSpec,
    find_elbow_45, find_forged_fitting, find_pipe_cap, find_reducer, find_tee,
};
use crate::platform::parser::{load_all_platform_standards, load_platform_standards};
use crate::platform::types::{PlatformStandardItem, SeiPlatformStandard};
use crate::saddle::tables::SADDLE_STANDARDS;
use crate::saddle::types::{SaddleIndexKey, SaddleStandardRecord};
use crate::skirt_chair_tables::{
    SKIRT_CHAIR_DIM_PENDING_SOURCE, SKIRT_CHAIR_TRANSCRIPTION_REVIEWED, SkirtChairDimRecord,
    find_skirt_chair_dim,
};
use crate::steel_pipes::{
    PipeScheduleSpec, PipeSeries, SteelPipeRecord, find_pipe_schedule_exact, find_steel_pipe,
    lookup_pipe_schedule_wall_mm,
};
use crate::structural_steel::{
    StructuralSectionKind, StructuralSectionRecord, find_structural_section,
    select_stiffening_section_by_ix,
};
use crate::support_details::{
    EarLugDetailRecord, LegSupportDetailRecord, find_ear_lug_detail_by_code,
    find_leg_support_detail,
};
use crate::vessel_flange::{
    VESSEL_FLANGE_STANDARDS, VesselFlangeIndexKey, VesselFlangeRecord, VesselFlangeType,
};
use crate::vessel_gaskets::{
    ClassSpiralGasketRecord, KammprofileGasketRecord, RingJointGasketRecord, SmallAccessoryRecord,
    VesselGasketKind, VesselGasketRecord, find_class_spiral_gasket, find_kammprofile_gasket,
    find_ring_joint_gasket, find_small_accessory, find_vessel_gasket,
};

/// 内部存储全局预构建静态索引容器
pub(crate) struct StandardsStorage {
    pub(crate) flanges: HashMap<FlangeIndexKey, UnifiedFlangeRecord>,
    pub(crate) raw_flange_count: usize,
    pub(crate) flange_load_error: Option<String>,
    pub(crate) heads_eha: HashMap<u32, HeadSpecRecord>,
    pub(crate) heads_tha: HashMap<u32, HeadSpecRecord>,
    pub(crate) heads_hha: HashMap<u32, HeadSpecRecord>,
    pub(crate) heads_sdh: HashMap<u32, HeadSpecRecord>,
    pub(crate) saddles: HashMap<SaddleIndexKey, SaddleStandardRecord>,
    pub(crate) forgings: HashMap<ForgingIndexKey, ForgingNeckSpec>,
    pub(crate) platform: PlatformStandardItem,
    pub(crate) platforms: Vec<PlatformStandardItem>,
    pub(crate) vessel_flanges: HashMap<VesselFlangeIndexKey, VesselFlangeRecord>,
}

impl StandardsStorage {
    fn load_all() -> Self {
        let (flanges, raw_flange_count, flange_load_error) = match load_all_flanges_with_count() {
            Ok((flanges, count)) => (flanges, count, None),
            Err(error) => (HashMap::new(), 0, Some(error)),
        };

        let mut heads_eha = HashMap::new();
        let mut heads_tha = HashMap::new();
        let mut heads_hha = HashMap::new();
        let mut heads_sdh = HashMap::new();
        for &dn in &HEAD_DN_LIST {
            heads_eha.insert(dn, compute_eha_spec(dn));
            heads_tha.insert(dn, compute_tha_spec(dn));
            heads_hha.insert(dn, compute_hha_spec(dn));
            heads_sdh.insert(dn, compute_sdh_spec(dn));
        }

        let mut saddles = HashMap::new();
        for record in SADDLE_STANDARDS {
            let key = SaddleIndexKey {
                saddle_type: record.saddle_type.as_str().to_uppercase(),
                wrap_angle_deg: record.wrap_angle_deg.round() as u32,
                dn: record.dn_mm,
            };
            saddles.insert(key, record.clone());
        }

        let forgings = load_all_forgings();
        let platform = load_platform_standards();
        let platforms = load_all_platform_standards();

        let mut vessel_flanges = HashMap::new();
        for vf in VESSEL_FLANGE_STANDARDS {
            let key = VesselFlangeIndexKey {
                flange_type: vf.flange_type,
                pn_bar: vf.pn_bar,
                dn_mm: vf.dn_mm,
            };
            vessel_flanges.insert(key, *vf);
        }

        Self {
            flanges,
            raw_flange_count,
            flange_load_error,
            heads_eha,
            heads_tha,
            heads_hha,
            heads_sdh,
            saddles,
            forgings,
            platform,
            platforms,
            vessel_flanges,
        }
    }
}

/// 全局唯一静态单例
static STORAGE: LazyLock<StandardsStorage> = LazyLock::new(StandardsStorage::load_all);

/// 工业标准库统一公开门面
pub struct StandardsCatalog;

impl StandardsCatalog {
    /// 获取全部内置国家标准 / 行业标准总表（均带年号与完整标准名称）
    #[inline]
    pub fn all_standard_citations() -> &'static [StandardCitation] {
        ALL_STANDARD_CITATIONS
    }

    /// 获取底层标准数据源中收录的法兰总原始记录数 (确切为 3,157 条)
    #[inline]
    pub fn raw_flange_count() -> usize {
        STORAGE.raw_flange_count
    }

    /// 法兰表加载状态，失败时返回带资产名和行定位的解析错误。
    pub fn flange_data_status() -> Result<usize, &'static str> {
        match STORAGE.flange_load_error.as_deref() {
            Some(error) => Err(error),
            None => Ok(STORAGE.raw_flange_count),
        }
    }

    /// 核心通用法兰多维检索 (O(1))
    #[inline]
    pub fn find_flange(
        std: FlangeStandard,
        ftype: FlangeType,
        pressure: f64,
        dn: f64,
    ) -> Option<&'static UnifiedFlangeRecord> {
        let designation = PressureDesignation::for_standard(std, pressure)?;
        Self::find_flange_designated(std, ftype, designation, dn)
    }

    /// 以明确的 PN / Class 压力等级查询管法兰。
    #[inline]
    #[must_use]
    pub fn find_flange_designated(
        std: FlangeStandard,
        ftype: FlangeType,
        pressure: PressureDesignation,
        dn: f64,
    ) -> Option<&'static UnifiedFlangeRecord> {
        if !dn.is_finite() {
            return None;
        }
        let key = FlangeIndexKey {
            standard: std,
            flange_type: ftype,
            pressure,
            dn_fixed: dn.round() as i64,
        };
        STORAGE.flanges.get(&key)
    }

    /// 欧标 HG/T 20592-2009 《钢制管法兰（PN系列）》带颈对焊 (WN) 快捷检索
    #[inline]
    pub fn find_flange_20592_wn(pn_bar: f64, dn_mm: f64) -> Option<&'static UnifiedFlangeRecord> {
        Self::find_flange(
            FlangeStandard::Hgt20592_2009,
            FlangeType::WeldNeck,
            pn_bar,
            dn_mm,
        )
    }

    /// 美标 HG/T 20615-2009 《钢制管法兰（Class系列）》带颈对焊 (WN) 快捷检索
    #[inline]
    pub fn find_flange_20615_wn(class: u32, dn_mm: f64) -> Option<&'static UnifiedFlangeRecord> {
        Self::find_flange(
            FlangeStandard::Hgt20615_2009,
            FlangeType::WeldNeck,
            class as f64,
            dn_mm,
        )
    }

    /// 美标 HG/T 20615-2009 《钢制管法兰（Class系列）》长高颈 (LWN) 快捷检索
    #[inline]
    pub fn find_flange_20615_lwn(class: u32, dn_mm: f64) -> Option<&'static UnifiedFlangeRecord> {
        Self::find_flange(
            FlangeStandard::Hgt20615_2009,
            FlangeType::LongWeldNeck,
            class as f64,
            dn_mm,
        )
    }

    /// 大口径 HG/T 20623-2009 《大直径钢制管法兰（Class系列）》A/B 系列 (WN / BL) 快捷检索
    pub fn find_flange_20623_large(
        series: &str,
        ftype: &str,
        class: u32,
        dn_mm: f64,
    ) -> Option<&'static UnifiedFlangeRecord> {
        let std = match series.trim().to_uppercase().as_str() {
            "A" | "SERIES A" => FlangeStandard::Hgt20623A_2009,
            "B" | "SERIES B" => FlangeStandard::Hgt20623B_2009,
            _ => return None,
        };

        let flange_type = match ftype.trim().to_uppercase().as_str() {
            "WN" | "WELDNECK" => FlangeType::WeldNeck,
            "BL" | "BLIND" => FlangeType::Blind,
            _ => return None,
        };

        Self::find_flange(std, flange_type, class as f64, dn_mm)
    }

    /// GB/T 25198-2023 《压力容器封头》2:1 椭圆形封头 (EHA) 规格检索
    #[inline]
    pub fn find_head_eha(dn: u32) -> Option<&'static HeadSpecRecord> {
        STORAGE.heads_eha.get(&dn)
    }

    /// GB/T 25198-2023 《压力容器封头》标准碟形封头 (THA) 规格检索
    #[inline]
    pub fn find_head_tha(dn: u32) -> Option<&'static HeadSpecRecord> {
        STORAGE.heads_tha.get(&dn)
    }

    /// GB/T 25198-2023 《压力容器封头》半球形封头 (HHA) 规格检索
    #[inline]
    pub fn find_head_hha(dn: u32) -> Option<&'static HeadSpecRecord> {
        STORAGE.heads_hha.get(&dn)
    }

    /// GB/T 25198-2023 《压力容器封头》球冠形封头 (SDH) 规格检索
    #[inline]
    pub fn find_head_sdh(dn: u32) -> Option<&'static HeadSpecRecord> {
        STORAGE.heads_sdh.get(&dn)
    }

    /// 按 GB/T 25198-2023 强类型型式键查询标准尺寸记录。
    ///
    /// EHB 与 THB 按表 1 以外径为基准，尺寸关系依赖名义厚度与直边参数，不能复用
    /// EHA / THA 的内径基准静态行。当前目录尚未录入这两类的参数化关系式，因此返回 `None`。
    #[inline]
    pub fn find_head_by_type(
        head_type: HeadStandardType,
        nominal_diameter_mm: u32,
    ) -> Option<&'static HeadSpecRecord> {
        match head_type {
            HeadStandardType::EHA => Self::find_head_eha(nominal_diameter_mm),
            HeadStandardType::THA => Self::find_head_tha(nominal_diameter_mm),
            HeadStandardType::HHA => Self::find_head_hha(nominal_diameter_mm),
            HeadStandardType::SDH => Self::find_head_sdh(nominal_diameter_mm),
            HeadStandardType::EHB | HeadStandardType::THB => None,
        }
    }

    /// NB/T 47065.1-2018 《容器支座 第1部分：鞍式支座》标准规格检索
    #[inline]
    pub fn find_saddle(
        saddle_type: &str,
        wrap_angle_deg: u32,
        dn: u32,
    ) -> Option<&'static SaddleStandardRecord> {
        if dn > 2000 && !crate::saddle::SADDLE_TRANSCRIPTION_REVIEWED {
            return None;
        }
        let key = SaddleIndexKey {
            saddle_type: saddle_type.trim().to_uppercase(),
            wrap_angle_deg,
            dn,
        };
        STORAGE.saddles.get(&key)
    }

    /// NB/T 47065.2-2018 《容器支座 第2部分：腿式支座》标准规格检索
    #[inline]
    pub fn find_leg_support(
        series_group: &str,
        section_size_mm: f64,
    ) -> Option<&'static LegSupportRecord> {
        find_leg_support(series_group, section_size_mm)
    }

    /// 查询已签核的裙座螺栓座尺寸。来源待核时不返回工程参考数据。
    #[must_use]
    pub fn find_skirt_chair_dim(bolt_spec: &str) -> Option<&'static SkirtChairDimRecord> {
        find_skirt_chair_dim(bolt_spec)
    }

    /// 列出已签核的裙座螺栓座尺寸。
    #[must_use]
    pub fn list_skirt_chair_dims() -> &'static [SkirtChairDimRecord] {
        if SKIRT_CHAIR_TRANSCRIPTION_REVIEWED {
            SKIRT_CHAIR_DIM_PENDING_SOURCE
        } else {
            &[]
        }
    }

    /// NB/T 47065.3-2018 《容器支座 第3部分：耳式支座》标准规格检索
    #[inline]
    pub fn find_ear_lug_support(min_load_kn: f64) -> Option<&'static EarLugSupportRecord> {
        find_ear_lug_support(min_load_kn)
    }

    /// HG/T 21574-2018 《化工设备吊耳设计选用规范》吊耳检索（SP/AX/TP）
    #[inline]
    pub fn find_lifting_lug(
        lug_code: &str,
        rated_load_ton: f64,
    ) -> Option<&'static LiftingLugRecord> {
        find_lifting_lug(lug_code, rated_load_ton)
    }

    /// HG/T 21574-2018 侧壁板式吊耳（SP）细部几何检索（力臂 L1/L3、销孔、板厚等）
    ///
    /// 超表上限返回 `None`，不静默降级到更小规格。
    #[inline]
    pub fn find_sp_lug_detail(rated_load_ton: f64) -> Option<&'static SpLugDetailRecord> {
        find_sp_lug_detail(rated_load_ton)
    }

    /// HG/T 21619-1986 / HG/T 21620-1986 《压力容器视镜》检索
    #[inline]
    pub fn find_sight_glass(
        is_oblong: bool,
        dn_mm: u32,
        pn_bar: u32,
    ) -> Option<&'static SightGlassRecord> {
        find_sight_glass(is_oblong, dn_mm, pn_bar)
    }

    /// NB/T 47027-2012 《压力容器法兰用紧固件》等长双头螺柱自动算长
    #[inline]
    pub fn calc_nbt47027_stud(
        bolt_dia_mm: f64,
        flange_ring_t_mm: f64,
        gasket_t_mm: f64,
        lining_extra_mm: f64,
    ) -> StudBoltCalcResult {
        calc_nbt47027_stud(bolt_dia_mm, flange_ring_t_mm, gasket_t_mm, lining_extra_mm)
    }

    /// GB/T 16749-2018 《压力容器波形膨胀节》标准系列检索
    #[inline]
    pub fn find_expansion_joint(dn_mm: u32) -> Option<&'static ExpansionJointStandardRecord> {
        find_expansion_joint(dn_mm)
    }

    /// HG/T 21618-1998 《丝网除沫器》标准系列检索
    #[inline]
    pub fn find_demister(mesh_type: &str) -> Option<&'static DemisterStandardRecord> {
        find_demister(mesh_type)
    }

    /// 04-1484 通用带颈高压承压锻件接管检索
    #[inline]
    pub fn find_forging_04_1484(dn: u32, class: u32) -> Option<&'static ForgingNeckSpec> {
        STORAGE.forgings.get(&ForgingIndexKey { dn, class })
    }

    /// SEI D-CV510901C-2024 设备平台标准图成套规范参数获取
    #[inline]
    pub fn get_sei_platform_standards() -> &'static SeiPlatformStandard {
        &STORAGE.platform
    }

    /// 获取全部已收录平台标准图规范条目（含 `D-CV510901C-2024` 与 `HG/T 21543-2009`）
    #[inline]
    #[must_use]
    pub fn list_platform_standards() -> &'static [PlatformStandardItem] {
        &STORAGE.platforms
    }

    /// 按标准代号检索平台标准条目（支持 `D-CV510901C` / `SEI` 与 `HG/T 21543` 系列）
    #[must_use]
    pub fn find_platform_standard(standard_code: &str) -> Option<&'static PlatformStandardItem> {
        let upper = standard_code.trim().to_ascii_uppercase();
        if upper.is_empty() {
            return None;
        }
        if upper.contains("D-CV510901C") || upper.contains("SEI") {
            return STORAGE
                .platforms
                .iter()
                .find(|p| p.standard.to_ascii_uppercase().contains("D-CV510901C"));
        }
        if upper.contains("21543") {
            return STORAGE
                .platforms
                .iter()
                .find(|p| p.standard.contains("21543"));
        }
        STORAGE
            .platforms
            .iter()
            .find(|p| p.standard.eq_ignore_ascii_case(standard_code.trim()))
    }

    /// NB/T 47021~47023-2012 压力容器设备法兰检索 (O(1))。
    /// 仅当 `pn_bar` 是表内等级值时命中。0.25 MPa 为历史键 2，2.5 MPa 为 25。
    #[inline]
    #[must_use]
    pub fn find_vessel_flange(
        flange_type: VesselFlangeType,
        pn_bar: u32,
        dn_mm: u32,
    ) -> Option<&'static VesselFlangeRecord> {
        if !crate::vessel_flange::VESSEL_FLANGE_TRANSCRIPTION_REVIEWED {
            return None;
        }
        STORAGE.vessel_flanges.get(&VesselFlangeIndexKey {
            flange_type,
            pn_bar,
            dn_mm,
        })
    }

    /// NB/T 47020-2012 表 1（印刷 7 / PDF 7）明确指定的替用压力档。
    /// 返回实际采用的原表记录，其公称压力可能高于请求值。
    #[must_use]
    pub fn select_vessel_flange(
        flange_type: VesselFlangeType,
        pn_mpa: f64,
        dn_mm: f64,
    ) -> Option<&'static VesselFlangeRecord> {
        let pn = crate::vessel_flange_pressure_key(pn_mpa)?;
        let dn = dn_mm as u32;
        if (dn_mm - f64::from(dn)).abs() >= 1e-8 || !dn_mm.is_finite() {
            return None;
        }
        let table_pn = match (flange_type, pn, dn) {
            (VesselFlangeType::TypeAFlatWeld, 2, 300..=650)
            | (VesselFlangeType::TypeAFlatWeld, 6, 300..=400) => 10,
            (VesselFlangeType::TypeBFlatWeld, 2, 2200 | 2400) => 6,
            _ => pn,
        };
        Self::find_vessel_flange(flange_type, table_pn, dn)
    }

    /// 获取全部已收录容器设备法兰列表
    #[inline]
    pub fn list_vessel_flanges() -> &'static [VesselFlangeRecord] {
        if crate::vessel_flange::VESSEL_FLANGE_TRANSCRIPTION_REVIEWED {
            VESSEL_FLANGE_STANDARDS
        } else {
            &[]
        }
    }

    /// GB/T 9124.1/.2-2019 与 SH/T 3406-2022 管法兰兼容别名检索 (O(1))
    #[inline]
    #[must_use]
    pub fn find_flange_by_alias(
        alias: FlangeStandardAlias,
        ftype: FlangeType,
        pressure: f64,
        dn_mm: f64,
    ) -> Option<AliasedFlangeLookup> {
        find_flange_by_alias(alias, ftype, pressure, dn_mm)
    }

    /// 按标准代号字符串统一检索（兼容 HG/T 20592/20615/20623A/B、GB/T 9124.1/.2、SH/T 3406）
    #[inline]
    #[must_use]
    pub fn find_flange_by_standard_name(
        standard_name: &str,
        ftype: FlangeType,
        pressure: f64,
        dn_mm: f64,
    ) -> Option<AliasedFlangeLookup> {
        find_flange_by_standard_name(standard_name, ftype, pressure, dn_mm)
    }

    /// NB/T 11025-2022 《补强圈》标准规格检索
    #[inline]
    #[must_use]
    pub fn find_reinforcing_pad(dn_mm: u32) -> Option<&'static ReinforcingPadRecord> {
        find_reinforcing_pad(dn_mm)
    }

    /// HG/T 21515~21535-2014 人孔 / 手孔标准规格检索
    #[inline]
    #[must_use]
    pub fn find_manhole_handhole(
        is_handhole: bool,
        dn_mm: u32,
        pn_mpa: f64,
    ) -> Option<&'static ManholeHandholeRecord> {
        find_manhole_handhole(is_handhole, dn_mm, pn_mpa)
    }

    /// 遍历人孔与手孔统一目录，含主表和补充表记录。
    pub fn iter_manhole_handhole_records() -> impl Iterator<Item = &'static ManholeHandholeRecord> {
        crate::component_tables::all_manhole_handhole_records()
    }

    /// 手孔标准行检索：只按 DN / PN / 是否快开归入的分册内就近扩容，分册无收录行返回 `None`
    #[inline]
    #[must_use]
    pub fn find_handhole(
        dn_mm: u32,
        pn_mpa: f64,
        is_quick_open: bool,
    ) -> Option<&'static ManholeHandholeRecord> {
        find_handhole(dn_mm, pn_mpa, is_quick_open)
    }

    /// 手孔所属分册的标准号（如 `"HG/T 21530-2014"`）；无法归入分册时为总则 `"HG/T 21514-2014"`
    #[inline]
    #[must_use]
    pub fn handhole_series_standard(pn_mpa: f64, is_quick_open: bool) -> &'static str {
        handhole_series_standard(pn_mpa, is_quick_open)
    }

    /// 手孔未命中标准原表时的分册提示：所属分册尚未收录该规格，或压力超出
    /// HG/T 21528~21535-2014 快开 / 非快开分册的最高等级
    #[must_use]
    pub fn handhole_series_hint(pn_mpa: f64, is_quick_open: bool) -> String {
        select_handhole_series(pn_mpa, is_quick_open).map_or_else(
            || String::from("该压力超出 HG/T 21528~21535 快开或非快开分册的最高等级"),
            |s| format!("所属分册 {} 尚未收录该规格", s.citation),
        )
    }

    /// 按完整标准号或分册号、密封面、DN、PN 精确检索人孔或手孔标准表。
    /// 标准号或密封面未指定时返回 `None`。
    #[inline]
    #[must_use]
    pub fn find_manhole_handhole_exact(
        is_handhole: bool,
        standard_filter: Option<&str>,
        facing_filter: Option<&str>,
        dn_mm: u32,
        pn_mpa: f64,
    ) -> Option<&'static ManholeHandholeRecord> {
        find_manhole_handhole_exact(is_handhole, standard_filter, facing_filter, dn_mm, pn_mpa)
    }

    /// GB/T 12459-2025 45° 长半径弯头规格检索
    #[inline]
    #[must_use]
    pub fn find_elbow_45(dn_mm: u32) -> Option<&'static Elbow45Spec> {
        find_elbow_45(dn_mm)
    }

    /// GB/T 12459-2025 等径 / 异径三通规格检索
    #[inline]
    #[must_use]
    pub fn find_tee(run_dn_mm: u32, branch_dn_mm: u32) -> Option<&'static TeeSpec> {
        find_tee(run_dn_mm, branch_dn_mm)
    }

    /// GB/T 12459-2025 同心 / 偏心大小头规格检索
    #[inline]
    #[must_use]
    pub fn find_reducer(large_dn_mm: u32, small_dn_mm: u32) -> Option<&'static ReducerSpec> {
        find_reducer(large_dn_mm, small_dn_mm)
    }

    /// GB/T 12459-2025 对焊管帽规格检索
    #[inline]
    #[must_use]
    pub fn find_pipe_cap(dn_mm: u32) -> Option<&'static PipeCapSpec> {
        find_pipe_cap(dn_mm)
    }

    /// GB/T 14383-2021 锻制半管接头 / 管箍 / 丝堵规格检索
    #[inline]
    #[must_use]
    pub fn find_forged_fitting(
        kind: ForgedFittingKind,
        dn_mm: u32,
        class_rating: u32,
    ) -> Option<&'static ForgedFittingSpec> {
        find_forged_fitting(kind, dn_mm, class_rating)
    }

    /// HG/T 20613 / 20634-2009 管法兰配对紧固件成套规格检索
    #[inline]
    #[must_use]
    pub fn find_flange_bolt_set(
        series: &str,
        pressure_rating: u32,
        dn_mm: u32,
    ) -> Option<&'static FlangeBoltSetSpec> {
        find_flange_bolt_set(series, pressure_rating, dn_mm)
    }

    /// GB/T 6170-2015 螺母与 GB/T 97.1-2002 平垫圈规格检索
    #[inline]
    #[must_use]
    pub fn find_hex_nut_washer(thread_dia_mm: u32) -> Option<&'static HexNutWasherSpec> {
        find_hex_nut_washer(thread_dia_mm)
    }

    /// GB/T 799-2020 地脚螺栓规格检索
    #[inline]
    #[must_use]
    pub fn find_anchor_bolt(size_or_dia: &str) -> Option<&'static AnchorBoltSpec> {
        find_anchor_bolt(size_or_dia)
    }

    /// GB/T 706-2016 / GB/T 11263-2017 热轧型钢（角钢/槽钢/工字钢/H型钢）规格检索
    #[inline]
    #[must_use]
    pub fn find_structural_section(designation: &str) -> Option<&'static StructuralSectionRecord> {
        find_structural_section(designation)
    }

    /// 按最小惯性矩 Ix 选型加强圈 / 支撑用热轧型钢
    #[inline]
    #[must_use]
    pub fn select_stiffening_section_by_ix(
        kind: StructuralSectionKind,
        min_ix_cm4: f64,
    ) -> Option<&'static StructuralSectionRecord> {
        select_stiffening_section_by_ix(kind, min_ix_cm4)
    }

    /// GB/T 9948-2025 / GB/T 8163-2018 钢管外径与标准壁厚系列检索
    #[inline]
    #[must_use]
    pub fn find_steel_pipe(dn_mm: u32, series: PipeSeries) -> Option<&'static SteelPipeRecord> {
        find_steel_pipe(dn_mm, series)
    }

    /// GB/T 17395 / ASME B36.10M 钢管 Ia/Ib 外径与 SCH 壁厚精确检索
    #[inline]
    #[must_use]
    pub fn find_pipe_schedule(dn_mm: u32) -> Option<&'static PipeScheduleSpec> {
        find_pipe_schedule_exact(dn_mm)
    }

    /// 按 DN 与 A/B 配管系列精确查询钢管外径（mm）
    #[inline]
    #[must_use]
    pub fn lookup_pipe_od_by_series(dn_mm: u32, series: PipeSeries) -> Option<f64> {
        let dn = f64::from(dn_mm);
        let values: Vec<f64> = STORAGE
            .flanges
            .values()
            .filter(|record| {
                record.standard == FlangeStandard::Hgt20592_2009
                    && (record.dn_mm - dn).abs() <= 1e-6
            })
            .filter_map(|record| match series {
                PipeSeries::SeriesA => record.pipe_od_a(),
                PipeSeries::SeriesB => record.pipe_od_b(),
            })
            .collect();
        let first = *values.first()?;
        values
            .iter()
            .all(|value| (value - first).abs() <= 1e-6)
            .then_some(first)
    }

    /// 按 DN 与 SCH 壁厚代号精确查询壁厚（mm）
    #[inline]
    #[must_use]
    pub fn lookup_pipe_schedule_wall_mm(dn_mm: u32, schedule_code: &str) -> Option<f64> {
        lookup_pipe_schedule_wall_mm(dn_mm, schedule_code)
    }

    /// 防腐衬里（钢衬四氟/衬塑/衬胶）法兰翻边与螺栓加长 ΔL 规格检索
    #[inline]
    #[must_use]
    pub fn find_lining_flange_spec(dn_mm: u32) -> Option<&'static LiningFlangeSpec> {
        find_lining_flange_spec(dn_mm)
    }

    /// 计算防腐衬里法兰配对螺栓加长后的标准长度（mm）
    #[inline]
    #[must_use]
    pub fn calc_lined_bolt_length_mm(base_length_mm: f64, dn_mm: u32) -> f64 {
        calc_lined_bolt_length_mm(base_length_mm, dn_mm)
    }

    /// 防腐衬里放气 / 检漏孔（信号孔）结构规范检索
    #[inline]
    #[must_use]
    pub fn find_vent_hole_boss(lining_code: &str) -> Option<&'static VentHoleBossSpec> {
        find_vent_hole_boss(lining_code)
    }

    /// HG/T 21584 / 21588-2016 磁翻板与玻璃板液位计检索
    #[inline]
    #[must_use]
    pub fn find_level_gauge(
        is_magnetic: bool,
        pn_bar: u32,
        center_distance_mm: f64,
    ) -> Option<&'static LevelGaugeStandardRecord> {
        find_level_gauge(is_magnetic, pn_bar, center_distance_mm)
    }

    /// GB/T 12243-2021 弹簧直接载荷式安全阀检索
    #[inline]
    #[must_use]
    pub fn find_safety_valve(
        inlet_dn_mm: u32,
        pn_bar: u32,
    ) -> Option<&'static SafetyValveStandardRecord> {
        find_safety_valve(inlet_dn_mm, pn_bar)
    }

    /// GB/T 567.1-2012 爆破片安全装置检索
    #[inline]
    #[must_use]
    pub fn find_rupture_disc(
        dn_mm: u32,
        pn_bar: u32,
    ) -> Option<&'static RuptureDiscStandardRecord> {
        find_rupture_disc(dn_mm, pn_bar)
    }

    /// SY/T 0511.1-2010 呼吸阀 / GB/T 13347-2010 阻火器检索
    #[inline]
    #[must_use]
    pub fn find_breather_arrestor(
        device_kind: &str,
        dn_mm: u32,
    ) -> Option<&'static BreatherArrestorRecord> {
        find_breather_arrestor(device_kind, dn_mm)
    }

    /// SH/T 3007-2014 储罐透光孔 / 量油孔 / 清扫孔检索
    #[inline]
    #[must_use]
    pub fn find_tank_hatch(hatch_kind: &str, dn_mm: u32) -> Option<&'static TankHatchRecord> {
        find_tank_hatch(hatch_kind, dn_mm)
    }

    /// NB/T 47024~47026-2012 设备法兰专用垫片检索（`service_pn_bar` 见 [`find_vessel_gasket`]）
    #[inline]
    #[must_use]
    pub fn find_vessel_gasket(
        kind: VesselGasketKind,
        dn_mm: u32,
        service_pn_bar: Option<u32>,
    ) -> Option<&'static VesselGasketRecord> {
        find_vessel_gasket(kind, dn_mm, service_pn_bar)
    }

    /// 按密封面型式（RF / FF / MFM / TG / RJ）修正管法兰螺柱标准长度（mm）
    #[inline]
    #[must_use]
    pub fn stud_length_for_facing_mm(base_rf_length_mm: f64, facing: &str) -> f64 {
        stud_length_for_facing_mm(base_rf_length_mm, facing)
    }

    /// 按 HG/T 20613-2009 官方螺柱长度系列向上查表圆整（mm，超 300 mm 返回 `None`）
    #[inline]
    #[must_use]
    pub fn round_hgt20613_stud_length_mm(required_length_mm: f64) -> Option<f64> {
        round_hgt20613_stud_length_mm(required_length_mm)
    }

    /// GB/T 985.1-2008 / GB/T 985.2-2008 推荐坡口标准表记录检索
    #[inline]
    #[must_use]
    pub fn find_gb985_groove_record(
        standard_filter: Option<&str>,
        mapped_groove_type: &str,
        thickness_mm: f64,
    ) -> Option<&'static Gb985GrooveRecord> {
        find_gb985_groove_record(standard_filter, mapped_groove_type, thickness_mm)
    }

    /// GB/T 985.1-2008 / GB/T 985.2-2008 推荐坡口几何参数查表（mm / deg）
    #[inline]
    #[must_use]
    pub fn recommend_gb985_geometry(
        standard_filter: Option<&str>,
        mapped_groove_type: &str,
        thickness_mm: f64,
    ) -> Option<Gb985RecommendedGeometry> {
        recommend_gb985_geometry(standard_filter, mapped_groove_type, thickness_mm)
    }

    /// HG/T 20631-2009 美标 Class 系列缠绕式垫片检索
    #[inline]
    #[must_use]
    pub fn find_class_spiral_gasket(
        class_rating: u16,
        dn_mm: u32,
    ) -> Option<&'static ClassSpiralGasketRecord> {
        find_class_spiral_gasket(class_rating, dn_mm)
    }

    /// HG/T 20611-2009 金属齿形组合垫片检索
    #[inline]
    #[must_use]
    pub fn find_kammprofile_gasket(dn_mm: u32) -> Option<&'static KammprofileGasketRecord> {
        find_kammprofile_gasket(dn_mm)
    }

    /// HG/T 20612-2009 / ASME B16.20 RTJ 八角金属环垫检索
    #[inline]
    #[must_use]
    pub fn find_ring_joint_gasket(ring_or_dn: &str) -> Option<&'static RingJointGasketRecord> {
        find_ring_joint_gasket(ring_or_dn)
    }

    /// HG/T 20583-2020 / SH/T 3098-2011 铭牌座、接地耳、保温钉与支承圈检索
    #[inline]
    #[must_use]
    pub fn find_small_accessory(code: &str) -> Option<&'static SmallAccessoryRecord> {
        find_small_accessory(code)
    }

    /// NB/T 47065.2-2018 腿式支座官方原表细部尺寸检索（型式 `"A"`/`"B"`/`"C"` + 公称直径 DN）
    #[inline]
    #[must_use]
    pub fn find_leg_support_detail(
        official_type: &str,
        dn_mm: u32,
    ) -> Option<&'static LegSupportDetailRecord> {
        find_leg_support_detail(official_type, dn_mm)
    }

    /// NB/T 47065.3-2018 耳式支座官方原表细部尺寸检索（型号代号 `"A1"`~`"C8"`）
    #[inline]
    #[must_use]
    pub fn find_ear_lug_detail_by_code(model_code: &str) -> Option<&'static EarLugDetailRecord> {
        find_ear_lug_detail_by_code(model_code)
    }

    /// HG/T 21574-2018 轴式吊耳（AXA/AXB/AXC）细部几何检索（10t~300t，超上限返回 `None`）
    #[inline]
    #[must_use]
    pub fn find_ax_lug_detail(rated_load_ton: f64) -> Option<&'static AxLugDetailRecord> {
        find_ax_lug_detail(rated_load_ton)
    }

    /// HG/T 21574-2018 顶部板式吊耳（TPA/TPB）细部几何检索（1t~15t，超上限返回 `None`）
    #[inline]
    #[must_use]
    pub fn find_tp_lug_detail(rated_load_ton: f64) -> Option<&'static PlateLugDetailRecord> {
        find_tp_lug_detail(rated_load_ton)
    }

    /// HG/T 21574-2018 卧式设备板式吊耳（HP）细部几何检索（3.5t~15t，超上限返回 `None`）
    #[inline]
    #[must_use]
    pub fn find_hp_lug_detail(rated_load_ton: f64) -> Option<&'static PlateLugDetailRecord> {
        find_hp_lug_detail(rated_load_ton)
    }

    /// HG/T 21574-2018 尾部吊耳（APA/APB）细部几何检索（10t~300t，超上限返回 `None`）
    #[inline]
    #[must_use]
    pub fn find_ap_lug_detail(rated_load_ton: f64) -> Option<&'static ApLugDetailRecord> {
        find_ap_lug_detail(rated_load_ton)
    }
}
