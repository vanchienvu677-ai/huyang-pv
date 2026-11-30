//! GHPV View 风格零依赖离线 HTML 数字化交付看图包导出引擎
//!
//! 将 `PvDocument` + `EvaluatedScene` + `ExportBomTable` + `ExportTechSummary`
//! 编译为单个可脱离桌面端、零网络依赖直接在任意浏览器打开的 `.html` 数字化交付包：
//! - 左侧：可搜索元件树 + 显隐开关 + 制造完工状态标识
//! - 中央：纯 HTML5 Canvas 3D 交互视口（左键旋转 / 滚轮缩放 / 右键平移 / 爆炸图 / 管口黄牌 / 车间变绿）
//! - 右侧：GHPV View 蓝线下划线三联面板（工程参数 / 零部件 BOM / 内衬与制造进度）

use crate::dto::{ExportBomTable, ExportReport, ExportStats, ExportTechSummary};
use crate::error::ExportError;
use pv_kernel::EvaluatedScene;
use pv_model::{MfgStage, PvDocument};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;
use std::path::Path;

/// 离线 HTML 数字化交付包导出选项
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct HtmlDeliveryOptions {
    /// 每个构件最多采样的 3D 轮廓线段数（防止超大型模型 HTML 体积过大）
    pub max_edges_per_part: usize,
    /// 默认是否以车间制造变绿模式打开
    pub default_workshop_mode: bool,
}

impl Default for HtmlDeliveryOptions {
    fn default() -> Self {
        Self {
            max_edges_per_part: 320,
            default_workshop_mode: false,
        }
    }
}

/// 生成单文件离线 GHPV View HTML 字符串
pub fn export_html_delivery_to_string(
    doc: &PvDocument,
    scene: &EvaluatedScene,
    bom: Option<&ExportBomTable>,
    tech: Option<&ExportTechSummary>,
    options: &HtmlDeliveryOptions,
) -> Result<(String, ExportStats), ExportError> {
    let fallback_bom;
    let bom_ref = match bom {
        Some(b) => b,
        None => {
            fallback_bom = ExportBomTable::from_document_and_scene(doc, scene);
            &fallback_bom
        }
    };

    let (done_cnt, total_cnt) = doc.workshop_progress();
    let mut parts_json = String::from("[");
    let mut total_edges = 0_usize;

    for (idx, part) in scene.parts.iter().enumerate() {
        if idx > 0 {
            parts_json.push(',');
        }
        // 均匀抽样硬边线段（每 2 个顶点构成 1 条 3D 线段）
        let seg_count = part.mesh.edge_positions.len() / 2;
        let max_segs = options.max_edges_per_part.max(24);
        let step = (seg_count / max_segs).max(1);

        let mut edges_arr = String::from("[");
        let mut emitted = 0_usize;
        let mut i = 0_usize;
        while i + 1 < part.mesh.edge_positions.len() && emitted < max_segs {
            let p0 = part.mesh.edge_positions[i];
            let p1 = part.mesh.edge_positions[i + 1];
            if emitted > 0 {
                edges_arr.push(',');
            }
            let _ = write!(
                edges_arr,
                "[{:.1},{:.1},{:.1},{:.1},{:.1},{:.1}]",
                p0[0], p0[1], p0[2], p1[0], p1[1], p1[2]
            );
            emitted += 1;
            i += 2 * step;
        }
        edges_arr.push(']');
        total_edges += emitted;

        let nozzle_json = match &part.nozzle_label {
            Some((pos, lbl)) => format!(
                "{{\"x\":{:.1},\"y\":{:.1},\"z\":{:.1},\"text\":\"{}\"}}",
                pos.x,
                pos.y,
                pos.z,
                escape_js(lbl)
            ),
            None => "null".to_string(),
        };

        let _ = write!(
            parts_json,
            "{{\"id\":{},\"name\":\"{}\",\"type\":\"{}\",\"spec\":\"{}\",\"color\":\"rgb({},{},{})\",\"visible\":{},\"done\":{},\"weight\":{:.2},\"ex\":[{:.1},{:.1},{:.1}],\"nozzle\":{},\"edges\":{}}}",
            part.node_id,
            escape_js(&part.name),
            escape_js(&part.type_label),
            escape_js(&part.spec),
            part.visual.r,
            part.visual.g,
            part.visual.b,
            part.visual.visible,
            part.mfg_stage == MfgStage::Completed,
            part.props.weight_kg,
            part.explode_offset_mm.x,
            part.explode_offset_mm.y,
            part.explode_offset_mm.z,
            nozzle_json,
            edges_arr
        );
    }
    parts_json.push(']');

    let mut bom_rows_html = String::new();
    for row in &bom_ref.rows {
        let _ = write!(
            bom_rows_html,
            "<tr><td>{:02}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{:.2}</td></tr>",
            row.item_no,
            escape_html(&row.name),
            escape_html(&row.material),
            row.quantity,
            escape_html(&row.standard_or_drawing),
            row.total_weight_kg
        );
    }

    let tsg_str = tech
        .map(|t| t.tsg21_category.as_str())
        .unwrap_or(scene.summary.tsg21_category.as_str());
    let ptest_str = tech
        .map(|t| t.pressure_test_desc.as_str())
        .unwrap_or("按 GB/T 150.1-2024 核算");
    let ndt_str = tech
        .map(|t| t.ndt_requirement.as_str())
        .unwrap_or("按图样及 NB/T 47013-2023");

    let center = if scene.total_aabb.is_valid() {
        scene.total_aabb.center()
    } else {
        glam::Vec3::ZERO
    };
    let diag = if scene.total_aabb.is_valid() {
        let min = glam::Vec3::from(scene.total_aabb.min);
        let max = glam::Vec3::from(scene.total_aabb.max);
        max.distance(min).max(1000.0)
    } else {
        4000.0
    };

    let m = &doc.meta;
    let s = &scene.summary;
    let pct = if total_cnt > 0 {
        (done_cnt as f64 / total_cnt as f64) * 100.0
    } else {
        0.0
    };

    let html = format!(
        r#"<!DOCTYPE html>
<html lang="zh-CN">
<head>
<meta charset="UTF-8">
<meta name="viewport" content="width=device-width, initial-scale=1.0">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'">
<title>{tag} {name} — PVStudio View 数字化交付包</title>
<style>
*{{box-sizing:border-box;margin:0;padding:0;font-family:-apple-system,"PingFang SC","Microsoft YaHei",sans-serif;}}
body{{display:flex;flex-direction:column;height:100vh;background:#f5f7fa;color:#1e293b;overflow:hidden;}}
header{{height:44px;background:#fff;border-bottom:1px solid #d4dce6;display:flex;align-items:center;padding:0 12px;gap:10px;}}
.badge{{background:#d02a2a;color:#fff;font-weight:700;font-size:11px;padding:3px 8px;border-radius:10px;}}
.title{{font-weight:600;font-size:14px;color:#0e58a2;}}
.sub{{font-size:12px;color:#64748b;}}
.spacer{{flex:1;}}
.btn{{background:#f6f9fc;border:1px solid #d4dce6;border-radius:4px;padding:4px 10px;font-size:12px;cursor:pointer;color:#1e293b;}}
.btn:hover{{background:#e8f3ff;border-color:#90c2f4;color:#0e58a2;}}
.btn.active{{background:#d6ebff;border-color:#1880da;color:#0e58a2;font-weight:600;}}
.btn.green.active{{background:#e8faef;border-color:#20b256;color:#10843a;}}
main{{flex:1;display:flex;min-height:0;}}
aside.left{{width:260px;background:#fff;border-right:1px solid #d4dce6;display:flex;flex-direction:column;}}
aside.right{{width:330px;background:#fff;border-left:1px solid #d4dce6;display:flex;flex-direction:column;}}
.panel-hdr{{background:#eef3f9;padding:8px 10px;font-size:12.5px;font-weight:600;border-bottom:1px solid #d4dce6;display:flex;justify-content:space-between;}}
.search-box{{padding:8px;border-bottom:1px solid #e2e8f0;}}
.search-box input{{width:100%;padding:5px 8px;border:1px solid #cbd5e1;border-radius:4px;font-size:12px;}}
.tree-list{{flex:1;overflow:auto;padding:6px;}}
.tree-item{{display:flex;align-items:center;gap:6px;padding:4px 6px;border-radius:4px;font-size:12px;cursor:pointer;}}
.tree-item:hover{{background:#f1f5f9;}}
.tree-item.sel{{background:#d6ebff;color:#0e58a2;font-weight:600;}}
.dot{{width:10px;height:10px;border-radius:2px;flex-shrink:0;border:1px solid rgba(0,0,0,0.15);}}
.dot.hidden{{background:transparent!important;border:1.5px solid #94a3b8;}}
.viewport{{flex:1;position:relative;background:linear-gradient(180deg,#d8ecfa 0%,#f7fbff 100%);overflow:hidden;}}
canvas{{width:100%;height:100%;display:block;cursor:grab;}}
canvas:active{{cursor:grabbing;}}
.hud-top{{position:absolute;top:12px;left:12px;background:rgba(255,255,255,0.92);border:1px solid #20b256;border-radius:5px;padding:6px 12px;font-size:12px;color:#127a38;font-weight:600;display:none;}}
.dock{{position:absolute;bottom:14px;left:50%;transform:translateX(-50%);background:rgba(255,255,255,0.94);border:1px solid #d4dce6;border-radius:16px;padding:4px 10px;display:flex;gap:6px;align-items:center;box-shadow:0 2px 10px rgba(15,23,42,0.08);}}
.tabs{{display:flex;border-bottom:1px solid #d4dce6;padding:0 10px;gap:14px;background:#fff;}}
.tab{{padding:8px 2px;font-size:12px;color:#475569;cursor:pointer;border-bottom:2px solid transparent;}}
.tab.active{{color:#1880da;font-weight:600;border-bottom-color:#1880da;}}
.tab-body{{flex:1;overflow:auto;padding:10px;font-size:12px;}}
table{{width:100%;border-collapse:collapse;font-size:11.5px;}}
th,td{{padding:5px 6px;border-bottom:1px solid #e2e8f0;text-align:left;}}
th{{background:#f8fafc;color:#475569;font-weight:600;position:sticky;top:0;}}
.kv-key{{color:#64748b;width:42%;}}
footer{{height:24px;background:#f5f7fa;border-top:1px solid #d4dce6;padding:0 10px;display:flex;align-items:center;font-size:11.5px;color:#475569;gap:16px;}}
</style>
</head>
<body>
<header>
  <span class="badge">PV</span>
  <span class="title">{tag} — {name}</span>
  <span class="sub">PVStudio View 离线数字化交付包</span>
  <span class="spacer"></span>
  <button class="btn green" id="btnWorkshop" onclick="toggleWorkshop()">车间报工看板 ({done_cnt}/{total_cnt})</button>
  <button class="btn active" id="btnNozzle" onclick="toggleNozzles()">管口黄牌</button>
  <button class="btn" id="btnExplode" onclick="toggleExplode()">爆炸图</button>
  <button class="btn" onclick="resetView()">适配全机</button>
</header>
<main>
  <aside class="left">
    <div class="panel-hdr"><span>元件树</span><span>{part_count} 项</span></div>
    <div class="search-box"><input id="treeSearch" placeholder="按名称/规格搜索..." oninput="renderTree()"></div>
    <div class="tree-list" id="treeList"></div>
  </aside>
  <section class="viewport">
    <canvas id="cadCanvas"></canvas>
    <div class="hud-top" id="workshopHud">智能车间制造看板 · 已完工 {done_cnt}/{total_cnt} 件 ({pct:.1}%) — 绿=完工</div>
    <div class="dock">
      <button class="btn" onclick="setView(-0.7,0.35)">轴测</button>
      <button class="btn" onclick="setView(0,0)">前视</button>
      <button class="btn" onclick="setView(Math.PI/2,0)">右视</button>
      <button class="btn" onclick="setView(0,Math.PI/2-0.01)">俯视</button>
      <button class="btn" onclick="showAll()">显示全部</button>
    </div>
  </section>
  <aside class="right">
    <div class="panel-hdr"><span>模型数据</span><span id="selTag">整机概览</span></div>
    <div class="tabs">
      <div class="tab active" onclick="switchTab(0,this)">工程参数</div>
      <div class="tab" onclick="switchTab(1,this)">零部件 BOM</div>
      <div class="tab" onclick="switchTab(2,this)">内衬与法规</div>
    </div>
    <div class="tab-body" id="tab0">
      <div id="selCard" style="margin-bottom:10px;padding:8px;background:#f8fafc;border:1px solid #e2e8f0;border-radius:4px;">点击左侧树节点查看单体规格与重量</div>
      <table>
        <tr><td class="kv-key">设备位号</td><td>{tag}</td></tr>
        <tr><td class="kv-key">设备名称</td><td>{name}</td></tr>
        <tr><td class="kv-key">建设单位</td><td>{client}</td></tr>
        <tr><td class="kv-key">设计规范</td><td>{code}</td></tr>
        <tr><td class="kv-key">壳/管设计压力</td><td>{pa:.2} / {pb:.2} MPa</td></tr>
        <tr><td class="kv-key">壳/管设计温度</td><td>{ta:.0} / {tb:.0} ℃</td></tr>
        <tr><td class="kv-key">工作介质</td><td>{medium}</td></tr>
        <tr><td class="kv-key">金属总净重</td><td><b>{dry_w:.1} kg</b></td></tr>
        <tr><td class="kv-key">操作总重</td><td>{op_w:.1} kg</td></tr>
        <tr><td class="kv-key">充水试压重</td><td>{hy_w:.1} kg</td></tr>
        <tr><td class="kv-key">设备总容积</td><td>{vol:.3} m³</td></tr>
        <tr><td class="kv-key">内/外表面积</td><td>{in_a:.2} / {out_a:.2} m²</td></tr>
      </table>
    </div>
    <div class="tab-body" id="tab1" style="display:none;">
      <table>
        <thead><tr><th>件号</th><th>名称</th><th>材料</th><th>数</th><th>标准/类型</th><th>总重(kg)</th></tr></thead>
        <tbody>{bom_rows_html}</tbody>
      </table>
    </div>
    <div class="tab-body" id="tab2" style="display:none;">
      <table>
        <tr><td class="kv-key">TSG 21 划类</td><td>{tsg}</td></tr>
        <tr><td class="kv-key">耐压试验</td><td>{ptest}</td></tr>
        <tr><td class="kv-key">无损检测要求</td><td>{ndt}</td></tr>
        <tr><td class="kv-key">特种防腐内衬</td><td>{lining_kind}</td></tr>
        <tr><td class="kv-key">内衬厚度</td><td>{lining_thk:.1} mm</td></tr>
        <tr><td class="kv-key">电火花检测</td><td>{spark_kv:.1} kV</td></tr>
        <tr><td class="kv-key">车间完工进度</td><td>{done_cnt} / {total_cnt} 件 ({pct:.1}%)</td></tr>
      </table>
    </div>
  </aside>
</main>
<footer>
  <span>操作：左键旋转 | 滚轮缩放 | 右键平移</span>
  <span class="spacer"></span>
  <span>净重: {dry_w:.1} kg | 容积: {vol:.3} m³ | {tsg}</span>
</footer>
<script>
const PARTS = {parts_json};
const CENTER = [{cx:.1},{cy:.1},{cz:.1}];
const DIAG = {diag:.1};
// P1-S5：PARTS 以内嵌 JS 字面量载入，构件字符串仍含原始尖括号与 &，
// 回填 innerHTML 前必须做 HTML 转义，防止构件名/规格中的
// img onerror 等标签载荷在选中单体卡片时被执行。
function escHtml(s){{
  return String(s).replace(/&/g,'&amp;').replace(/</g,'&lt;').replace(/>/g,'&gt;').replace(/"/g,'&quot;').replace(/'/g,'&#39;');
}}
let yaw = -0.78, pitch = 0.32, zoom = 1.0, panX = 0, panY = 0;
let explode = 0.0, workshopMode = {default_workshop}, showNozzles = true, selectedId = null;
const canvas = document.getElementById('cadCanvas');
const ctx = canvas.getContext('2d');

function resize(){{
  const dpr = window.devicePixelRatio || 1;
  canvas.width = canvas.clientWidth * dpr;
  canvas.height = canvas.clientHeight * dpr;
  ctx.setTransform(dpr,0,0,dpr,0,0);
  draw();
}}
window.addEventListener('resize', resize);

function project(x,y,z){{
  const dx = x - CENTER[0], dy = y - CENTER[1], dz = z - CENTER[2];
  const cy = Math.cos(yaw), sy = Math.sin(yaw);
  const cp = Math.cos(pitch), sp = Math.sin(pitch);
  const x1 = dx*cy - dy*sy;
  const y1 = dx*sy + dy*cy;
  const z1 = dz;
  const y2 = y1*cp - z1*sp;
  const z2 = y1*sp + z1*cp;
  const scale = (Math.min(canvas.clientWidth, canvas.clientHeight) * 0.72 / DIAG) * zoom;
  return [canvas.clientWidth*0.5 + panX + x1*scale, canvas.clientHeight*0.5 + panY - z2*scale, y2];
}}

function draw(){{
  const w = canvas.clientWidth, h = canvas.clientHeight;
  ctx.clearRect(0,0,w,h);
  for(const p of PARTS){{
    if(!p.visible) continue;
    const isSel = p.id === selectedId;
    ctx.strokeStyle = isSel ? '#1880da' : (workshopMode && p.done ? '#20b256' : p.color);
    ctx.lineWidth = isSel ? 2.0 : 1.1;
    ctx.beginPath();
    const ox = p.ex[0]*explode, oy = p.ex[1]*explode, oz = p.ex[2]*explode;
    for(const e of p.edges){{
      const a = project(e[0]+ox, e[1]+oy, e[2]+oz);
      const b = project(e[3]+ox, e[4]+oy, e[5]+oz);
      ctx.moveTo(a[0], a[1]);
      ctx.lineTo(b[0], b[1]);
    }}
    ctx.stroke();
  }}
  if(showNozzles){{
    ctx.font = 'bold 11.5px sans-serif';
    ctx.textAlign = 'center';
    ctx.textBaseline = 'middle';
    for(const p of PARTS){{
      if(!p.visible || !p.nozzle) continue;
      const ox = p.ex[0]*explode, oy = p.ex[1]*explode, oz = p.ex[2]*explode;
      const pt = project(p.nozzle.x+ox, p.nozzle.y+oy, p.nozzle.z+oz);
      const tw = ctx.measureText(p.nozzle.text).width + 10;
      ctx.fillStyle = p.id===selectedId ? '#1880da' : 'rgba(255,250,214,0.94)';
      ctx.strokeStyle = p.id===selectedId ? '#0e58a2' : '#c6ae60';
      ctx.lineWidth = 1;
      ctx.beginPath();
      ctx.roundRect(pt[0]-tw/2, pt[1]-9, tw, 18, 4);
      ctx.fill(); ctx.stroke();
      ctx.fillStyle = p.id===selectedId ? '#fff' : '#1e293b';
      ctx.fillText(p.nozzle.text, pt[0], pt[1]);
    }}
  }}
}}

let dragging = 0, lx = 0, ly = 0;
canvas.addEventListener('mousedown', e => {{ dragging = e.button === 2 ? 2 : 1; lx = e.clientX; ly = e.clientY; }});
window.addEventListener('mouseup', () => dragging = 0);
canvas.addEventListener('contextmenu', e => e.preventDefault());
window.addEventListener('mousemove', e => {{
  if(!dragging) return;
  const dx = e.clientX - lx, dy = e.clientY - ly;
  lx = e.clientX; ly = e.clientY;
  if(dragging === 1){{ yaw -= dx*0.008; pitch = Math.max(-1.55, Math.min(1.55, pitch + dy*0.008)); }}
  else {{ panX += dx; panY += dy; }}
  draw();
}});
canvas.addEventListener('wheel', e => {{ e.preventDefault(); zoom = Math.max(0.2, Math.min(10, zoom * (e.deltaY < 0 ? 1.12 : 0.89))); draw(); }}, {{passive:false}});

function renderTree(){{
  const q = document.getElementById('treeSearch').value.trim().toLowerCase();
  const el = document.getElementById('treeList');
  el.innerHTML = '';
  for(const p of PARTS){{
    if(q && !p.name.toLowerCase().includes(q) && !p.spec.toLowerCase().includes(q)) continue;
    const row = document.createElement('div');
    row.className = 'tree-item' + (p.id===selectedId ? ' sel' : '');
    const dot = document.createElement('span');
    dot.className = 'dot' + (p.visible ? '' : ' hidden');
    dot.style.background = (workshopMode && p.done) ? '#20b256' : p.color;
    dot.title = '点击切换显示/隐藏';
    dot.onclick = ev => {{ ev.stopPropagation(); p.visible = !p.visible; renderTree(); draw(); }};
    const lbl = document.createElement('span');
    lbl.textContent = p.name;
    row.appendChild(dot); row.appendChild(lbl);
    row.onclick = () => {{
      selectedId = p.id;
      document.getElementById('selTag').textContent = p.name;
      document.getElementById('selCard').innerHTML = '<b>'+escHtml(p.name)+'</b> ('+escHtml(p.type)+')<br>规格：'+escHtml(p.spec)+'<br>单重：<b>'+p.weight.toFixed(2)+' kg</b>';
      renderTree(); draw();
    }};
    el.appendChild(row);
  }}
}}

function switchTab(idx, btn){{
  for(let i=0;i<3;i++) document.getElementById('tab'+i).style.display = i===idx ? 'block' : 'none';
  document.querySelectorAll('.tab').forEach(t => t.classList.remove('active'));
  btn.classList.add('active');
}}
function toggleWorkshop(){{
  workshopMode = !workshopMode;
  document.getElementById('btnWorkshop').classList.toggle('active', workshopMode);
  document.getElementById('workshopHud').style.display = workshopMode ? 'block' : 'none';
  renderTree(); draw();
}}
function toggleNozzles(){{ showNozzles = !showNozzles; document.getElementById('btnNozzle').classList.toggle('active', showNozzles); draw(); }}
function toggleExplode(){{ explode = explode > 0.1 ? 0.0 : 0.45; document.getElementById('btnExplode').classList.toggle('active', explode > 0.1); draw(); }}
function setView(y,p){{ yaw = y; pitch = p; draw(); }}
function resetView(){{ yaw = -0.78; pitch = 0.32; zoom = 1.0; panX = 0; panY = 0; draw(); }}
function showAll(){{ PARTS.forEach(p => p.visible = true); renderTree(); draw(); }}

if(workshopMode){{
  document.getElementById('btnWorkshop').classList.add('active');
  document.getElementById('workshopHud').style.display = 'block';
}}
renderTree();
resize();
</script>
</body>
</html>"#,
        tag = escape_html(&m.equipment_tag),
        name = escape_html(&m.equipment_name),
        client = escape_html(&m.client),
        code = escape_html(&m.design_code),
        pa = m.design_pressure_a_mpa,
        pb = m.design_pressure_b_mpa,
        ta = m.design_temp_a_c,
        tb = m.design_temp_b_c,
        medium = escape_html(&m.medium),
        dry_w = s.dry_weight_kg,
        op_w = s.operating_weight_kg,
        hy_w = s.hydro_test_weight_kg,
        vol = s.total_internal_vol_m3,
        in_a = s.total_inner_area_m2,
        out_a = s.total_outer_area_m2,
        bom_rows_html = bom_rows_html,
        tsg = escape_html(tsg_str),
        ptest = escape_html(ptest_str),
        ndt = escape_html(ndt_str),
        lining_kind = escape_html(doc.lining.kind.label()),
        lining_thk = doc.lining.thickness_mm,
        spark_kv = doc.lining.spark_test_kv,
        done_cnt = done_cnt,
        total_cnt = total_cnt,
        pct = pct,
        part_count = scene.parts.len(),
        parts_json = parts_json,
        cx = center.x,
        cy = center.y,
        cz = center.z,
        diag = diag,
        default_workshop = options.default_workshop_mode,
    );

    let stats = ExportStats {
        byte_len: html.len(),
        entity_count: total_edges,
        instanced_tube_count: 0,
        tube_prototype_count: 0,
    };
    Ok((html, stats))
}

/// 将 GHPV View 离线 HTML 数字化交付包写入磁盘文件
pub fn export_html_delivery_to_file(
    path: impl AsRef<Path>,
    doc: &PvDocument,
    scene: &EvaluatedScene,
    bom: Option<&ExportBomTable>,
    tech: Option<&ExportTechSummary>,
    options: &HtmlDeliveryOptions,
) -> Result<ExportReport, ExportError> {
    let (html, stats) = export_html_delivery_to_string(doc, scene, bom, tech, options)?;
    let p = path.as_ref();
    if let Some(parent) = p.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .map_err(|e| ExportError::Io(format!("创建 HTML 交付包目录失败: {e}")))?;
    }
    std::fs::write(p, html.as_bytes())
        .map_err(|e| ExportError::Io(format!("写入 HTML 交付包文件失败: {e}")))?;
    Ok(ExportReport {
        format: "PVStudio 离线 HTML 数字化交付包".to_string(),
        output_path: Some(p.display().to_string()),
        stats,
        warnings: Vec::new(),
    })
}

/// HTML 文本转义（P1-S5：含单引号纵深，覆盖以 `'` 定界的属性/JS 字符串上下文）
fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

/// JS 字符串字面量转义（嵌入 `<script>` 内 JSON 字符串值时使用）。
///
/// P1-S5 纵深：除常规引号/反斜杠外，还拦截 `</script>` 断言向量（`<` `>`）、
/// 换行/回车、其余 C0 控制字符与 U+2028/U+2029 行终止符，防止载荷跨出
/// 字符串字面量或 script 标签边界。
fn escape_js(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\'' => out.push_str("\\'"),
            '<' => out.push_str("\\u003c"),
            '>' => out.push_str("\\u003e"),
            '\n' => out.push(' '),
            '\r' => {}
            '\u{2028}' => out.push_str("\\u2028"),
            '\u{2029}' => out.push_str("\\u2029"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use pv_kernel::evaluate_document;
    use pv_model::presets::preset_3e_128_kettle_exchanger;

    #[test]
    fn html_delivery_export_contains_interactive_viewer_and_bom() -> Result<(), ExportError> {
        let doc = preset_3e_128_kettle_exchanger();
        let scene = evaluate_document(&doc);
        let (html, stats) = export_html_delivery_to_string(
            &doc,
            &scene,
            None,
            None,
            &HtmlDeliveryOptions::default(),
        )?;
        assert!(html.contains("<!DOCTYPE html>"));
        assert!(html.contains("3E-128"));
        assert!(html.contains("cadCanvas"));
        assert!(stats.entity_count > 100);
        assert!(stats.byte_len > 4000);
        Ok(())
    }

    /// 审核 P1-S5 回归：设备名 / 介质名 / 构件名携带 `<script>` 注入时，HTML 正文与内嵌 JS 两类
    /// 上下文都必须转义（HTML 正文 `&lt;`，JS 字符串 `\u003c`），不得产生可执行脚本或逃逸出 script 块
    #[test]
    fn html_delivery_escapes_script_injection_in_user_fields() -> Result<(), ExportError> {
        let mut doc = preset_3e_128_kettle_exchanger();
        doc.meta.equipment_name = "<script>alert(1)</script>".to_string();
        doc.meta.medium = "</script><img src=x onerror=alert(2)>".to_string();
        // 构件名走 parts_json 的 JS 字符串上下文（escape_js）
        if let Some(mc) = doc
            .assemblies
            .first_mut()
            .and_then(|a| a.main_chain.first_mut())
        {
            mc.name = "<script>alert(3)</script>".to_string();
        }
        let scene = evaluate_document(&doc);
        let (html, _) = export_html_delivery_to_string(
            &doc,
            &scene,
            None,
            None,
            &HtmlDeliveryOptions::default(),
        )?;
        assert!(!html.contains("<script>alert"), "设备名 / 构件名注入未转义");
        assert!(
            !html.contains("</script><img"),
            "介质名逃逸出 script 上下文"
        );
        // 交付包自身不含任何 <img> 标签：介质名中的 img 标签必须以转义文本呈现
        assert!(!html.contains("<img"), "介质名中的标签未转义为纯文本");
        // JSON 上下文必须以 \u003c 呈现（escape_js 对 < 的转义）
        assert!(
            html.contains("\\u003cscript"),
            "构件名 JSON 上下文应对 < 做 \\u003c 转义"
        );
        Ok(())
    }

    /// P1-S5：项目名/建设单位/构件名等用户可控内容注入 `<script>` 载荷后，
    /// 导出 HTML 必须全部转义，不得出现可执行载荷；且页面必须带 CSP meta。
    #[test]
    fn html_delivery_escapes_script_payload_and_emits_csp() -> Result<(), ExportError> {
        let mut doc = preset_3e_128_kettle_exchanger();
        doc.meta.equipment_name = r#"<script>alert('xss')</script>"#.to_string();
        doc.meta.client = r#"<img src=x onerror=alert(1)>"#.to_string();
        doc.meta.medium = r#"</Script><svg onload=alert(2)>"#.to_string();
        // 构件级载荷：装配点名与主构件名（进入 parts_json 与 BOM 行）
        if let Some(ap) = doc.assemblies.first_mut() {
            ap.name = r#"<script>alert('part')</script>"#.to_string();
        }
        if let Some(ap) = doc.assemblies.first_mut()
            && let Some(mc) = ap.main_chain.first_mut()
        {
            mc.name = r#"<b onmouseover=alert(3)>筒体"#.to_string();
        }
        let scene = evaluate_document(&doc);
        let (html, _) = export_html_delivery_to_string(
            &doc,
            &scene,
            None,
            None,
            &HtmlDeliveryOptions::default(),
        )?;

        // CSP meta 存在且禁外链资源（离线单文件只允许内联脚本与内联样式）
        assert!(
            html.contains(
                r#"<meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'">"#
            ),
            "导出页必须携带 CSP meta"
        );

        // 任何原始可执行载荷都不得出现在输出中
        assert!(!html.contains("<script>alert"), "项目名载荷未被转义");
        assert!(!html.contains("<img src=x"), "建设单位载荷未被转义");
        assert!(!html.contains("<svg onload"), "介质载荷未被转义");
        assert!(!html.contains("<b onmouseover"), "构件名载荷未被转义");
        assert!(!html.contains("</Script>"), "载荷闭合标签未被转义");

        // HTML 上下文：标签与单引号均被转义
        assert!(
            html.contains("&lt;script&gt;alert(&#39;xss&#39;)&lt;/script&gt;"),
            "项目名应转义为 HTML 实体"
        );
        // JS/JSON 字符串上下文：`<` 被转义为 \u003c，防止 </script> 提前闭合脚本块
        assert!(
            html.contains("\\u003cb onmouseover"),
            "主构件名应转义为 JS unicode 转义"
        );

        // 运行时 innerHTML 回填路径必须经过 escHtml（JSON.parse 后字符串含原始 < >）
        assert!(html.contains("function escHtml("), "缺少 JS 侧转义函数");
        assert!(html.contains("escHtml(p.name)"), "单体卡片回填未转义构件名");
        Ok(())
    }

    /// P1-S5：escape_js 纵深——控制字符 / U+2028/2029 / 引号 / 尖括号全覆盖。
    #[test]
    fn escape_js_neutralizes_control_chars_and_line_separators() {
        let input = "<\"\u{0001}a\nb\u{2028}\u{2029}c\\'";
        assert_eq!(
            escape_js(input),
            "\\u003c\\\"\\u0001a b\\u2028\\u2029c\\\\\\'"
        );
    }

    /// P1-S5：escape_html 单引号纵深（属性上下文防逃逸）。
    #[test]
    fn escape_html_neutralizes_single_quotes() {
        assert_eq!(
            escape_html(r#"<a href='x'>&"#,),
            "&lt;a href=&#39;x&#39;&gt;&amp;"
        );
    }
}
