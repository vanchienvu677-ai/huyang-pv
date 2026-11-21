use std::collections::HashMap;
use std::sync::LazyLock;

use crate::accessories::{
    ALL_STANDARD_CITATIONS, DemisterStandardRecord, EarLugSupportRecord,
    ExpansionJointStandardRecord, LegSupportRecord, LiftingLugRecord, SightGlassRecord,
    StandardCitation, StudBoltCalcResult, calc_nbt47027_stud, find_demister, find_ear_lug_support,
    find_expansion_joint, find_leg_support, find_lifting_lug, find_sight_glass,
};
use crate::flange::{
    FlangeIndexKey, FlangeStandard, FlangeType, UnifiedFlangeRecord, load_all_flanges_with_count,
};
use crate::forging::parser::load_all_forgings;
use crate::forging::types::{ForgingIndexKey, ForgingNeckSpec};
use crate::head::tables::{
    HEAD_DN_LIST, compute_eha_spec, compute_hha_spec, compute_sdh_spec, compute_tha_spec,
};
use crate::head::types::HeadSpecRecord;
use crate::platform::parser::load_platform_standards;
use crate::platform::types::{PlatformStandardItem, SeiPlatformStandard};
use crate::saddle::tables::SADDLE_STANDARDS;
use crate::saddle::types::{SaddleIndexKey, SaddleStandardRecord};
use crate::vessel_flange::{
    VESSEL_FLANGE_STANDARDS, VesselFlangeIndexKey, VesselFlangeRecord, VesselFlangeType,
};

/// 内部存储全局预构建静态索引容器
pub(crate) struct StandardsStorage {
    pub(crate) flanges: HashMap<FlangeIndexKey, UnifiedFlangeRecord>,
    pub(crate) raw_flange_count: usize,
    pub(crate) heads_eha: HashMap<u32, HeadSpecRecord>,
    pub(crate) heads_tha: HashMap<u32, HeadSpecRecord>,
    pub(crate) heads_hha: HashMap<u32, HeadSpecRecord>,
    pub(crate) heads_sdh: HashMap<u32, HeadSpecRecord>,
    pub(crate) saddles: HashMap<SaddleIndexKey, SaddleStandardRecord>,
    pub(crate) forgings: HashMap<ForgingIndexKey, ForgingNeckSpec>,
    pub(crate) platform: PlatformStandardItem,
    pub(crate) vessel_flanges: HashMap<VesselFlangeIndexKey, VesselFlangeRecord>,
}

impl StandardsStorage {
    fn load_all() -> Self {
        let (flanges, raw_flange_count) = load_all_flanges_with_count();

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

        let mut vessel_flanges = HashMap::new();
        for vf in VESSEL_FLANGE_STANDARDS {
            let key = VesselFlangeIndexKey {
                flange_type: vf.flange_type,
                pn_bar: vf.pn_bar,
                dn_mm: vf.dn_mm,
            };
            vessel_flanges.insert(key, vf.clone());
        }

        Self {
            flanges,
            raw_flange_count,
            heads_eha,
            heads_tha,
            heads_hha,
            heads_sdh,
            saddles,
            forgings,
            platform,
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

    /// 获取底层标准数据源中收录的法兰总原始记录数 (确切为 1,866 条)
    #[inline]
    pub fn raw_flange_count() -> usize {
        STORAGE.raw_flange_count
    }

    /// 核心通用法兰多维检索 (O(1))
    #[inline]
    pub fn find_flange(
        std: FlangeStandard,
        ftype: FlangeType,
        pressure: f64,
        dn: f64,
    ) -> Option<&'static UnifiedFlangeRecord> {
        if !pressure.is_finite() || !dn.is_finite() {
            return None;
        }
        let key = FlangeIndexKey {
            standard: std,
            flange_type: ftype,
            pressure_fixed: (pressure * 100.0).round() as i64,
            dn_fixed: dn.round() as i64,
        };
        STORAGE.flanges.get(&key)
    }

    /// 欧标 HG/T 20592-2009 《钢制管法兰（PN系列）》带颈对焊 (WN) 快捷检索
    #[inline]
    pub fn find_flange_20592_wn(pn_bar: f64, dn_mm: f64) -> Option<&'static UnifiedFlangeRecord> {
        Self::find_flange(FlangeStandard::Hgt20592_2009, FlangeType::WeldNeck, pn_bar, dn_mm)
    }

    /// 美标 HG/T 20615-2009 《钢制管法兰（Class系列）》带颈对焊 (WN) 快捷检索
    #[inline]
    pub fn find_flange_20615_wn(class: u32, dn_mm: f64) -> Option<&'static UnifiedFlangeRecord> {
        Self::find_flange(FlangeStandard::Hgt20615_2009, FlangeType::WeldNeck, class as f64, dn_mm)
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

    /// NB/T 47065.1-2018 《容器支座 第1部分：鞍式支座》标准规格检索
    #[inline]
    pub fn find_saddle(
        saddle_type: &str,
        wrap_angle_deg: u32,
        dn: u32,
    ) -> Option<&'static SaddleStandardRecord> {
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

    /// NB/T 47021~47023-2012 压力容器设备法兰检索 (O(1))
    #[inline]
    pub fn find_vessel_flange(
        flange_type: VesselFlangeType,
        pn_bar: u32,
        dn_mm: u32,
    ) -> Option<&'static VesselFlangeRecord> {
        STORAGE.vessel_flanges.get(&VesselFlangeIndexKey {
            flange_type,
            pn_bar,
            dn_mm,
        })
    }

    /// 获取全部已收录容器设备法兰列表
    #[inline]
    pub fn list_vessel_flanges() -> &'static [VesselFlangeRecord] {
        VESSEL_FLANGE_STANDARDS
    }
}
