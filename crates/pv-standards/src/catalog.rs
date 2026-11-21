use std::collections::HashMap;
use std::sync::LazyLock;

use crate::flange::{
    load_all_flanges_with_count, FlangeIndexKey, FlangeStandard, FlangeType, UnifiedFlangeRecord,
};
use crate::forging::parser::load_all_forgings;
use crate::forging::types::{ForgingIndexKey, ForgingNeckSpec};
use crate::head::tables::{compute_eha_spec, compute_tha_spec, HEAD_DN_LIST};
use crate::head::types::HeadSpecRecord;
use crate::platform::parser::load_platform_standards;
use crate::platform::types::{PlatformStandardItem, SeiPlatformStandard};
use crate::saddle::tables::SADDLE_STANDARDS;
use crate::saddle::types::{SaddleIndexKey, SaddleStandardRecord};
use crate::vessel_flange::{
    VesselFlangeIndexKey, VesselFlangeRecord, VesselFlangeType, VESSEL_FLANGE_STANDARDS,
};

/// 内部存储全局预构建静态索引容器
pub(crate) struct StandardsStorage {
    pub(crate) flanges: HashMap<FlangeIndexKey, UnifiedFlangeRecord>,
    pub(crate) raw_flange_count: usize,
    pub(crate) heads_eha: HashMap<u32, HeadSpecRecord>,
    pub(crate) heads_tha: HashMap<u32, HeadSpecRecord>,
    pub(crate) saddles: HashMap<SaddleIndexKey, SaddleStandardRecord>,
    pub(crate) forgings: HashMap<ForgingIndexKey, ForgingNeckSpec>,
    pub(crate) platform: PlatformStandardItem,
    pub(crate) vessel_flanges: HashMap<VesselFlangeIndexKey, VesselFlangeRecord>,
}

impl StandardsStorage {
    fn load_all() -> Self {
        // 1. 加载并索引法兰全库 (20592, 20615, 20623A, 20623B)
        let (flanges, raw_flange_count) = load_all_flanges_with_count();

        // 2. 加载并索引封头全库 (EHA, THA)
        let mut heads_eha = HashMap::new();
        let mut heads_tha = HashMap::new();
        for &dn in &HEAD_DN_LIST {
            heads_eha.insert(dn, compute_eha_spec(dn));
            heads_tha.insert(dn, compute_tha_spec(dn));
        }

        // 3. 加载并索引鞍座全库 (BI, BII)
        let mut saddles = HashMap::new();
        for record in SADDLE_STANDARDS {
            let key = SaddleIndexKey {
                saddle_type: record.saddle_type.as_str().to_uppercase(),
                wrap_angle_deg: record.wrap_angle_deg.round() as u32,
                dn: record.dn_mm,
            };
            saddles.insert(key, record.clone());
        }

        // 4. 加载并索引锻件库 (04-1484)
        let forgings = load_all_forgings();

        // 5. 加载设备平台标准图 (SEI D-CV510901C)
        let platform = load_platform_standards();

        // 6. 加载并索引容器设备法兰 (NB/T 47021~47023-2012)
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

    /// 欧标 HG/T 20592-2009 带颈对焊 (WN) 快捷检索
    #[inline]
    pub fn find_flange_20592_wn(pn_bar: f64, dn_mm: f64) -> Option<&'static UnifiedFlangeRecord> {
        Self::find_flange(FlangeStandard::Hgt20592_2009, FlangeType::WeldNeck, pn_bar, dn_mm)
    }

    /// 美标 HG/T 20615-2009 带颈对焊 (WN) 快捷检索
    #[inline]
    pub fn find_flange_20615_wn(class: u32, dn_mm: f64) -> Option<&'static UnifiedFlangeRecord> {
        Self::find_flange(FlangeStandard::Hgt20615_2009, FlangeType::WeldNeck, class as f64, dn_mm)
    }

    /// 美标 HG/T 20615-2009 长高颈 (LWN) 快捷检索
    #[inline]
    pub fn find_flange_20615_lwn(class: u32, dn_mm: f64) -> Option<&'static UnifiedFlangeRecord> {
        Self::find_flange(FlangeStandard::Hgt20615_2009, FlangeType::LongWeldNeck, class as f64, dn_mm)
    }

    /// 大口径 HG/T 20623 A/B 系列 (WN / BL) 快捷检索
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

    /// GB/T 25198 2:1 椭圆形封头 (EHA) 规格检索
    #[inline]
    pub fn find_head_eha(dn: u32) -> Option<&'static HeadSpecRecord> {
        STORAGE.heads_eha.get(&dn)
    }

    /// GB/T 25198 标准碟形封头 (THA) 规格检索
    #[inline]
    pub fn find_head_tha(dn: u32) -> Option<&'static HeadSpecRecord> {
        STORAGE.heads_tha.get(&dn)
    }

    /// NB/T 47065.1 鞍座支座标准规格检索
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
