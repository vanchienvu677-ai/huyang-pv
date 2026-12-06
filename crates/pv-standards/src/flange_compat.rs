//! 国标 `GB/T 9124.1/.2-2019` 与石化 `SH/T 3406-2022` 钢制管法兰兼容查表层
//!
//! 工程依据：
//! - `GB/T 9124.1-2019`（PN 系列）与 `HG/T 20592-2009` 连接尺寸（外径 D、中心圆 K、螺栓孔数与孔径）在常规 PN2.5~PN160 完全一致；
//! - `GB/T 9124.2-2019`（Class 系列）与 `SH/T 3406-2022`（Class 系列）连接尺寸与 `HG/T 20615-2009` / `HG/T 20623-2009`（ASME B16.5 / B16.47）完全对齐。
//!
//! 本模块复用底层 3,157 条全量法兰索引，提供零冗余 O(1) 跨标准查表接口。

use crate::catalog::StandardsCatalog;
use crate::flange::{FlangeStandard, FlangeType, UnifiedFlangeRecord};
use serde::{Deserialize, Serialize};

/// 国标 / 石化管法兰标准别名枚举
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FlangeStandardAlias {
    /// GB/T 9124.1-2019 《钢制管法兰 第1部分：PN系列》
    Gbt9124Part1Pn,
    /// GB/T 9124.2-2019 《钢制管法兰 第2部分：Class系列》
    Gbt9124Part2Class,
    /// SH/T 3406-2022 《石油化工钢制管法兰》（PN 系列）
    Sht3406Pn,
    /// SH/T 3406-2022 《石油化工钢制管法兰》（Class 系列，含 DN650+ 大口径）
    Sht3406Class,
}

impl FlangeStandardAlias {
    /// 返回完整标准号（含年号）
    #[must_use]
    pub const fn code_with_year(self) -> &'static str {
        match self {
            Self::Gbt9124Part1Pn => "GB/T 9124.1-2019",
            Self::Gbt9124Part2Class => "GB/T 9124.2-2019",
            Self::Sht3406Pn | Self::Sht3406Class => "SH/T 3406-2022",
        }
    }
}

/// 跨标准法兰查询结果（附带目标标准号与底层尺寸真源记录）
#[derive(Debug, Clone, PartialEq)]
pub struct AliasedFlangeLookup {
    /// 目标调用标准号（如 `"GB/T 9124.1-2019"` / `"SH/T 3406-2022"`）
    pub target_standard: &'static str,
    /// 底层对应连接尺寸真源记录（HG/T 20592 / 20615 / 20623）
    pub record: &'static UnifiedFlangeRecord,
}

/// 按国标 `GB/T 9124.1/.2-2019` 或石化 `SH/T 3406-2022` 查询管法兰尺寸与重量
#[must_use]
pub fn find_flange_by_alias(
    alias: FlangeStandardAlias,
    ftype: FlangeType,
    pressure: f64,
    dn_mm: f64,
) -> Option<AliasedFlangeLookup> {
    let rec = match alias {
        FlangeStandardAlias::Gbt9124Part1Pn | FlangeStandardAlias::Sht3406Pn => {
            StandardsCatalog::find_flange(FlangeStandard::Hgt20592_2009, ftype, pressure, dn_mm)
        }
        FlangeStandardAlias::Gbt9124Part2Class | FlangeStandardAlias::Sht3406Class => {
            if dn_mm > 600.0 {
                StandardsCatalog::find_flange(
                    FlangeStandard::Hgt20623A_2009,
                    ftype,
                    pressure,
                    dn_mm,
                )
                .or_else(|| {
                    StandardsCatalog::find_flange(
                        FlangeStandard::Hgt20623B_2009,
                        ftype,
                        pressure,
                        dn_mm,
                    )
                })
            } else {
                StandardsCatalog::find_flange(FlangeStandard::Hgt20615_2009, ftype, pressure, dn_mm)
            }
        }
    }?;
    Some(AliasedFlangeLookup {
        target_standard: alias.code_with_year(),
        record: rec,
    })
}

/// 按标准名称字符串（覆盖 `HG/T 20592/20615/20623A/B`、`GB/T 9124.1/.2`、`SH/T 3406`）统一查询管法兰记录
#[must_use]
pub fn find_flange_by_standard_name(
    standard_name: &str,
    ftype: FlangeType,
    pressure: f64,
    dn_mm: f64,
) -> Option<AliasedFlangeLookup> {
    let s = standard_name.trim();
    if s.contains("9124.1") {
        find_flange_by_alias(FlangeStandardAlias::Gbt9124Part1Pn, ftype, pressure, dn_mm)
    } else if s.contains("9124.2") {
        find_flange_by_alias(
            FlangeStandardAlias::Gbt9124Part2Class,
            ftype,
            pressure,
            dn_mm,
        )
    } else if s.contains("3406") && s.to_ascii_lowercase().contains("class") {
        find_flange_by_alias(FlangeStandardAlias::Sht3406Class, ftype, pressure, dn_mm)
    } else if s.contains("3406") && s.to_ascii_lowercase().contains("pn") {
        find_flange_by_alias(FlangeStandardAlias::Sht3406Pn, ftype, pressure, dn_mm)
    } else if s.contains("20623A") {
        StandardsCatalog::find_flange(FlangeStandard::Hgt20623A_2009, ftype, pressure, dn_mm).map(
            |rec| AliasedFlangeLookup {
                target_standard: "HG/T 20623A-2009",
                record: rec,
            },
        )
    } else if s.contains("20623B") {
        StandardsCatalog::find_flange(FlangeStandard::Hgt20623B_2009, ftype, pressure, dn_mm).map(
            |rec| AliasedFlangeLookup {
                target_standard: "HG/T 20623B-2009",
                record: rec,
            },
        )
    } else if s.contains("20615") {
        StandardsCatalog::find_flange(FlangeStandard::Hgt20615_2009, ftype, pressure, dn_mm).map(
            |rec| AliasedFlangeLookup {
                target_standard: "HG/T 20615-2009",
                record: rec,
            },
        )
    } else if s.contains("20592") {
        StandardsCatalog::find_flange(FlangeStandard::Hgt20592_2009, ftype, pressure, dn_mm).map(
            |rec| AliasedFlangeLookup {
                target_standard: "HG/T 20592-2009",
                record: rec,
            },
        )
    } else {
        None
    }
}
