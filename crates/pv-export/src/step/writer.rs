//! ISO 10303-21 Part 21 实体编号器与文本流写入器（零 panic）

use crate::step::encoding::quote_step_string;
use std::fmt::Write as _;

/// STEP Part 21 实体引用 ID（如 `#42`）
pub type StepId = u64;

/// ISO 10303-21 AP214 写入器
#[derive(Debug, Default)]
pub struct StepWriter {
    next_id: StepId,
    data_lines: String,
    entity_count: usize,
}

impl StepWriter {
    /// 创建新的 Part 21 写入器
    #[must_use]
    pub fn new() -> Self {
        Self {
            next_id: 1,
            data_lines: String::with_capacity(64 * 1024),
            entity_count: 0,
        }
    }

    /// 分配并写入一条实体记录，返回其 `#id`
    pub fn push(&mut self, body: &str) -> StepId {
        let id = self.next_id;
        self.next_id += 1;
        self.entity_count += 1;
        let _ = writeln!(self.data_lines, "#{id}={body};");
        id
    }

    /// 已写入实体总数
    #[must_use]
    pub const fn entity_count(&self) -> usize {
        self.entity_count
    }

    /// 写入 `CARTESIAN_POINT`
    pub fn point(&mut self, name: &str, p: [f64; 3]) -> StepId {
        let q = quote_step_string(name);
        self.push(&format!(
            "CARTESIAN_POINT({q},({:.6},{:.6},{:.6}))",
            sanitize(p[0]),
            sanitize(p[1]),
            sanitize(p[2])
        ))
    }

    /// 写入 `DIRECTION`
    pub fn direction(&mut self, name: &str, d: [f64; 3]) -> StepId {
        let q = quote_step_string(name);
        self.push(&format!(
            "DIRECTION({q},({:.6},{:.6},{:.6}))",
            sanitize(d[0]),
            sanitize(d[1]),
            sanitize(d[2])
        ))
    }

    /// 写入 `AXIS2_PLACEMENT_3D`
    pub fn axis2_placement_3d(
        &mut self,
        name: &str,
        origin: [f64; 3],
        axis_z: [f64; 3],
        ref_x: [f64; 3],
    ) -> StepId {
        let p = self.point("", origin);
        let z = self.direction("", axis_z);
        let x = self.direction("", ref_x);
        let q = quote_step_string(name);
        self.push(&format!("AXIS2_PLACEMENT_3D({q},#{p},#{z},#{x})"))
    }

    /// 组装完整的 ISO 10303-21 AP214 文件正文
    #[must_use]
    pub fn finish(&self, file_name: &str, author: &str, organization: &str) -> String {
        let mut out = String::with_capacity(self.data_lines.len() + 1024);
        let q_file = quote_step_string(file_name);
        let q_author = quote_step_string(author);
        let q_org = quote_step_string(organization);

        out.push_str("ISO-10303-21;\n");
        out.push_str("HEADER;\n");
        out.push_str("FILE_DESCRIPTION(('PVStudio Pressure Vessel AP214 Assembly'),'2;1');\n");
        let ver = concat!("PVStudio v", env!("CARGO_PKG_VERSION"));
        let _ = writeln!(
            out,
            "FILE_NAME({q_file},'2026-11-21T00:00:00',({q_author}),({q_org}),'PVStudio pv-export','{ver}','');"
        );
        out.push_str("FILE_SCHEMA(('AUTOMOTIVE_DESIGN { 1 0 10303 214 1 1 1 1 }'));\n");
        out.push_str("ENDSEC;\n");
        out.push_str("DATA;\n");
        out.push_str(&self.data_lines);
        out.push_str("ENDSEC;\n");
        out.push_str("END-ISO-10303-21;\n");
        out
    }
}

#[inline]
fn sanitize(v: f64) -> f64 {
    if v.is_finite() {
        if v.abs() < 1e-12 { 0.0 } else { v }
    } else {
        0.0
    }
}
