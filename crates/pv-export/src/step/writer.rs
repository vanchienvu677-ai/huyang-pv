//! ISO 10303-21 Part 21 实体编号器与文本流写入器（零 panic、零热路径堆分配）

use crate::step::encoding::quote_step_string;
use crate::step::fast_fmt::{push_f64_fixed6, push_u64};
use std::io::{self, Write};

/// STEP Part 21 实体引用 ID（如 `#42`）
pub type StepId = u64;

/// ISO 10303-21 AP214 写入器
#[derive(Debug, Default)]
pub struct StepWriter {
    next_id: StepId,
    data_bytes: Vec<u8>,
    entity_count: usize,
}

impl StepWriter {
    /// 创建新的 Part 21 写入器
    #[must_use]
    pub fn new() -> Self {
        Self::with_capacity(64 * 1024)
    }

    /// 创建指定预分配字节容量的 Part 21 写入器（减少大型导出多次倍增拷贝）
    #[must_use]
    pub fn with_capacity(bytes: usize) -> Self {
        Self {
            next_id: 1,
            data_bytes: Vec::with_capacity(bytes),
            entity_count: 0,
        }
    }

    /// 分配并写入一条实体记录，返回其 `#id`
    pub fn push(&mut self, body: &str) -> StepId {
        let id = self.alloc_id();
        self.data_bytes.push(b'#');
        push_u64(&mut self.data_bytes, id);
        self.data_bytes.push(b'=');
        self.data_bytes.extend_from_slice(body.as_bytes());
        self.data_bytes.extend_from_slice(b";\n");
        id
    }

    #[inline]
    fn alloc_id(&mut self) -> StepId {
        let id = self.next_id;
        self.next_id += 1;
        self.entity_count += 1;
        id
    }

    /// 已写入实体总数
    #[must_use]
    pub const fn entity_count(&self) -> usize {
        self.entity_count
    }

    /// 写入 `CARTESIAN_POINT`（空名称时完全零堆分配）
    pub fn point(&mut self, name: &str, p: [f64; 3]) -> StepId {
        let id = self.alloc_id();
        let buf = &mut self.data_bytes;
        buf.push(b'#');
        push_u64(buf, id);
        if name.is_empty() {
            buf.extend_from_slice(b"=CARTESIAN_POINT('',(");
        } else {
            let q = quote_step_string(name);
            buf.extend_from_slice(b"=CARTESIAN_POINT(");
            buf.extend_from_slice(q.as_bytes());
            buf.extend_from_slice(b",(");
        }
        push_f64_fixed6(buf, p[0]);
        buf.push(b',');
        push_f64_fixed6(buf, p[1]);
        buf.push(b',');
        push_f64_fixed6(buf, p[2]);
        buf.extend_from_slice(b"));\n");
        id
    }

    /// 写入无名 `CARTESIAN_POINT`（`FACETED_BREP` 高频顶点专用零分配通道）
    #[inline]
    pub fn push_point_unnamed(&mut self, p: [f64; 3]) -> StepId {
        let id = self.alloc_id();
        let buf = &mut self.data_bytes;
        buf.push(b'#');
        push_u64(buf, id);
        buf.extend_from_slice(b"=CARTESIAN_POINT('',(");
        push_f64_fixed6(buf, p[0]);
        buf.push(b',');
        push_f64_fixed6(buf, p[1]);
        buf.push(b',');
        push_f64_fixed6(buf, p[2]);
        buf.extend_from_slice(b"));\n");
        id
    }

    /// 零堆分配写入单个三角面对应的 `POLY_LOOP` + `FACE_OUTER_BOUND` + `FACE`，返回 `FACE` ID
    #[inline]
    pub fn push_faceted_tri(&mut self, p0: StepId, p1: StepId, p2: StepId) -> StepId {
        let lp = self.alloc_id();
        let bound = self.alloc_id();
        let face = self.alloc_id();
        let buf = &mut self.data_bytes;

        buf.push(b'#');
        push_u64(buf, lp);
        buf.extend_from_slice(b"=POLY_LOOP('',(#");
        push_u64(buf, p0);
        buf.extend_from_slice(b",#");
        push_u64(buf, p1);
        buf.extend_from_slice(b",#");
        push_u64(buf, p2);
        buf.extend_from_slice(b"));\n#");

        push_u64(buf, bound);
        buf.extend_from_slice(b"=FACE_OUTER_BOUND('',#");
        push_u64(buf, lp);
        buf.extend_from_slice(b",.T.);\n#");

        push_u64(buf, face);
        buf.extend_from_slice(b"=FACE('',(#");
        push_u64(buf, bound);
        buf.extend_from_slice(b"));\n");

        face
    }

    /// 返回下一个待分配的实体 ID（不消耗编号）
    #[inline]
    pub const fn peek_next_id(&self) -> StepId {
        self.next_id
    }

    /// 预留字节缓冲容量，减少高频写入期间的内存重分配
    #[inline]
    pub fn reserve_bytes(&mut self, additional: usize) {
        self.data_bytes.reserve(additional);
    }

    /// 零中间容器写入等差 `FACE` ID 序列构成的 `CLOSED_SHELL`（专供连续 `push_faceted_tri` 零分配通道）
    pub fn push_closed_shell_strided(
        &mut self,
        quoted_name: &str,
        first_face_id: StepId,
        stride: StepId,
        count: usize,
    ) -> StepId {
        let id = self.alloc_id();
        let buf = &mut self.data_bytes;
        buf.reserve(quoted_name.len() + count * 9 + 32);
        buf.push(b'#');
        push_u64(buf, id);
        buf.extend_from_slice(b"=CLOSED_SHELL(");
        buf.extend_from_slice(quoted_name.as_bytes());
        buf.extend_from_slice(b",(");
        let mut fid = first_face_id;
        for idx in 0..count {
            if idx > 0 {
                buf.push(b',');
            }
            buf.push(b'#');
            push_u64(buf, fid);
            fid += stride;
        }
        buf.extend_from_slice(b"));\n");
        id
    }

    /// 零中间容器写入 `CLOSED_SHELL` 并返回其 ID
    #[allow(dead_code)]
    pub fn push_closed_shell(&mut self, quoted_name: &str, face_ids: &[StepId]) -> StepId {
        let id = self.alloc_id();
        let buf = &mut self.data_bytes;
        buf.reserve(quoted_name.len() + face_ids.len() * 9 + 32);
        buf.push(b'#');
        push_u64(buf, id);
        buf.extend_from_slice(b"=CLOSED_SHELL(");
        buf.extend_from_slice(quoted_name.as_bytes());
        buf.extend_from_slice(b",(");
        for (idx, &fid) in face_ids.iter().enumerate() {
            if idx > 0 {
                buf.push(b',');
            }
            buf.push(b'#');
            push_u64(buf, fid);
        }
        buf.extend_from_slice(b"));\n");
        id
    }

    /// 零堆分配写入 `FACETED_BREP` 并返回其 ID
    #[inline]
    pub fn push_faceted_brep(&mut self, quoted_name: &str, shell_id: StepId) -> StepId {
        let id = self.alloc_id();
        let buf = &mut self.data_bytes;
        buf.push(b'#');
        push_u64(buf, id);
        buf.extend_from_slice(b"=FACETED_BREP(");
        buf.extend_from_slice(quoted_name.as_bytes());
        buf.extend_from_slice(b",#");
        push_u64(buf, shell_id);
        buf.extend_from_slice(b");\n");
        id
    }

    /// 写入 `DIRECTION`（空名称时完全零堆分配）
    pub fn direction(&mut self, name: &str, d: [f64; 3]) -> StepId {
        let id = self.alloc_id();
        let buf = &mut self.data_bytes;
        buf.push(b'#');
        push_u64(buf, id);
        if name.is_empty() {
            buf.extend_from_slice(b"=DIRECTION('',(");
        } else {
            let q = quote_step_string(name);
            buf.extend_from_slice(b"=DIRECTION(");
            buf.extend_from_slice(q.as_bytes());
            buf.extend_from_slice(b",(");
        }
        push_f64_fixed6(buf, d[0]);
        buf.push(b',');
        push_f64_fixed6(buf, d[1]);
        buf.push(b',');
        push_f64_fixed6(buf, d[2]);
        buf.extend_from_slice(b"));\n");
        id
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
        let id = self.alloc_id();
        let buf = &mut self.data_bytes;
        buf.push(b'#');
        push_u64(buf, id);
        if name.is_empty() {
            buf.extend_from_slice(b"=AXIS2_PLACEMENT_3D('',#");
        } else {
            let q = quote_step_string(name);
            buf.extend_from_slice(b"=AXIS2_PLACEMENT_3D(");
            buf.extend_from_slice(q.as_bytes());
            buf.extend_from_slice(b",#");
        }
        push_u64(buf, p);
        buf.extend_from_slice(b",#");
        push_u64(buf, z);
        buf.extend_from_slice(b",#");
        push_u64(buf, x);
        buf.extend_from_slice(b");\n");
        id
    }

    /// 构建 STEP Part 21 头部字节串（与尾部共同构成完整 ISO 10303-21 文档）
    fn build_header(file_name: &str, author: &str, organization: &str) -> String {
        use std::fmt::Write as _;
        let q_file = quote_step_string(file_name);
        let q_author = quote_step_string(author);
        let q_org = quote_step_string(organization);
        let mut head = String::with_capacity(512);
        head.push_str("ISO-10303-21;\n");
        head.push_str("HEADER;\n");
        head.push_str("FILE_DESCRIPTION(('PVStudio Pressure Vessel AP214 Assembly'),'2;1');\n");
        let ver = concat!("PVStudio v", env!("CARGO_PKG_VERSION"));
        let _ = writeln!(
            head,
            "FILE_NAME({q_file},'2026-11-21T00:00:00',({q_author}),({q_org}),'PVStudio pv-export','{ver}','');"
        );
        head.push_str("FILE_SCHEMA(('AUTOMOTIVE_DESIGN { 1 0 10303 214 1 1 1 1 }'));\n");
        head.push_str("ENDSEC;\n");
        head.push_str("DATA;\n");
        head
    }

    const FOOTER: &'static str = "ENDSEC;\nEND-ISO-10303-21;\n";

    /// 流式写入完整 ISO 10303-21 AP214 文档至任意 `Write`（免除大体积正文二次拷贝），返回写入总字节数
    pub fn write_to_writer(
        &self,
        out: &mut impl Write,
        file_name: &str,
        author: &str,
        organization: &str,
    ) -> io::Result<usize> {
        let header = Self::build_header(file_name, author, organization);
        out.write_all(header.as_bytes())?;
        out.write_all(&self.data_bytes)?;
        out.write_all(Self::FOOTER.as_bytes())?;
        Ok(header.len() + self.data_bytes.len() + Self::FOOTER.len())
    }

    /// 组装完整的 ISO 10303-21 AP214 文件正文
    #[must_use]
    pub fn finish(&self, file_name: &str, author: &str, organization: &str) -> String {
        let header = Self::build_header(file_name, author, organization);
        let total = header.len() + self.data_bytes.len() + Self::FOOTER.len();
        let mut out = Vec::with_capacity(total);
        out.extend_from_slice(header.as_bytes());
        out.extend_from_slice(&self.data_bytes);
        out.extend_from_slice(Self::FOOTER.as_bytes());
        String::from_utf8(out).unwrap_or_default()
    }
}
