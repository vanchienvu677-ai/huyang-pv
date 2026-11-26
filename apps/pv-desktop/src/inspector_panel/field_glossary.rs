//! 压力容器工程属性国标/行标中文释义词典与子零件结构化详情描述
//!
//! 为右侧属性栏底部「工程释义条」及左侧元件树 4 级子零件选中详情提供统一的中文专业释义，
//! 遵循 GB/T 150、GB/T 151、GB/T 12337、NB/T 47065、HG/T 20592/20615、TSG 21 等规范。

use pv_model::{NodeId, PvDocument};
use std::borrow::Cow;

/// 子零件选中后的结构化工程详情（用于右侧属性栏蓝底详情卡片）
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubPartInspectorDetail {
    /// 子零件名称
    pub sub_name: String,
    /// 所属工程类别
    pub category: &'static str,
    /// 参考国标/行标编号
    pub standard: &'static str,
    /// 工艺与结构作用说明
    pub description: &'static str,
    /// 来自元件树提取的规格摘要
    pub spec_summary: String,
    /// 所属父构件名称
    pub parent_name: String,
    /// 父构件材料牌号
    pub parent_material: String,
}

/// 查询属性字段对应的国标/行标中文工程释义
#[must_use]
pub fn lookup_field_meaning(label: &str) -> Cow<'static, str> {
    let trimmed = label.trim();
    if let Some(exact) = exact_meaning(trimmed) {
        return Cow::Borrowed(exact);
    }

    // 去除末尾中英文括号单位后缀后再次精确查表，例如 "单重(kg)" -> "单重"
    let stripped = strip_trailing_unit(trimmed);
    if !stripped.is_empty()
        && stripped != trimmed
        && let Some(exact) = exact_meaning(stripped)
    {
        return Cow::Borrowed(exact);
    }

    // 通用工程关键词回退，保证任意动态字段均有可读中文解释
    if trimmed.contains("标准") || trimmed.contains("规范") {
        return Cow::Borrowed("该构件设计制造所执行的国家、化工或能源行业工程标准编号。");
    }
    if trimmed.contains("坐标") || trimmed.contains("定位") || trimmed.contains("标高") || trimmed.contains("起始") {
        return Cow::Borrowed("构件或装配点在三维设备坐标系中的安装定位尺寸，单位 mm。");
    }
    if trimmed.contains("方位角") || trimmed.contains("角度") || trimmed.contains("纬度") {
        return Cow::Borrowed("构件沿容器圆周或球壳表面的角度定位（0°~360°）。");
    }
    if trimmed.contains("直径") || trimmed.contains("外径") || trimmed.contains("内径") || trimmed.contains("限定圆") {
        return Cow::Borrowed("构件的径向特征公称或计算直径尺寸，单位 mm。");
    }
    if trimmed.contains("壁厚") || trimmed.contains("厚度") || trimmed.contains("板厚") || trimmed.contains('δ') {
        return Cow::Borrowed("受压或结构钢板、无缝管壁的名义或最小成形厚度，单位 mm。");
    }
    if trimmed.contains("长度") || trimmed.contains("高度") || trimmed.contains("宽度") || trimmed.contains("间距") || trimmed.contains("螺距") {
        return Cow::Borrowed("构件的轴向外形、跨度或排列节距尺寸，单位 mm。");
    }
    if trimmed.contains("数量") || trimmed.contains("根数") || trimmed.contains("头数") || trimmed.contains("分带") {
        return Cow::Borrowed("该零件或结构分组在当前装配单元中的成套数量。");
    }
    if trimmed.contains("螺栓") || trimmed.contains("螺柱") || trimmed.contains("拉杆") {
        return Cow::Borrowed("紧固件或管束拉杆的公称螺纹规格、直径与成套配置数量。");
    }
    if trimmed.contains("重") || trimmed.contains("质量") {
        return Cow::Borrowed("按几何实体体积与材料理论密度核算的金属或介质质量，单位 kg。");
    }
    if trimmed.contains("面积") {
        return Cow::Borrowed("用于保温绝热、涂装防腐、内衬或传热核算的表面积，单位 m²。");
    }
    if trimmed.contains("容积") || trimmed.contains("体积") {
        return Cow::Borrowed("实体金属体积或承压腔体几何内容积，单位 m³。");
    }

    if trimmed.is_empty() {
        Cow::Borrowed("悬停或点击任意属性字段，查看国标/行标工程释义。")
    } else {
        Cow::Owned(format!("工程属性字段「{trimmed}」的当前计算或设定数值。"))
    }
}

fn strip_trailing_unit(label: &str) -> &str {
    for (open, close) in [('(', ')'), ('（', '）')] {
        if let Some(without_close) = label.strip_suffix(close)
            && let Some(idx) = without_close.rfind(open)
        {
            return without_close[..idx].trim();
        }
    }
    label
}

fn exact_meaning(key: &str) -> Option<&'static str> {
    match key {
        // 装配点字段
        "装配点名" => Some("装配点是容器三维装配的局部坐标系原点；多壳体设备（如重叠换热器、主塔+副罐）可建立多个装配点。"),
        "方位型式" => Some("决定主构件串联的中心轴方向：卧式沿世界 +X 轴从左向右串联；立式沿世界 +Z 轴从下向上串联。"),
        "起始坐标 XYZ(mm)" | "起始 X(mm)" | "起始 Y(mm)" | "起始 Z(mm)" => {
            Some("装配点原点在全局三维坐标系中的起始位置偏移量（X/Y/Z），用于多壳体相对定位，单位 mm。")
        }
        "所含主构件" => Some("当前装配点主轴链上首尾顺接的承压主体与裙座等主构件数量。"),
        "所含附属件" => Some("挂载在当前装配点各主构件上的接管、支座、管束、内件与梯台总数。"),
        "装配点轴向总长" => Some("当前装配点所有主构件沿中心轴线串联后的总长度（含封头总深、筒体、法兰、裙座），单位 mm。"),
        "最大包络内径" => Some("当前装配点所有主构件的最大公称直径，用于校核设备间通道与自动排布间距，单位 mm。"),

        // 通用构件属性
        "元件名" => Some("当前构件在元件树、三维标牌、材料明细表 (BOM) 与工程图导出中的唯一显示名称。"),
        "模型颜色" => Some("构件在 3D 视口中的 RGBA 显示颜色；调低不透明度可半透明透视内部管束、塔盘或衬里。"),
        "详细参数" => Some("点击「设置」打开该构件的三段式参数对话框与工程示意简图，支持深度参数编辑。"),
        "执行标准" => Some("构件遵循的国家/行业设计制造标准（如 GB/T 150、GB/T 25198、NB/T 47021、HG/T 20592 等）。"),
        "元件类型" => Some("当前构件在压力容器三维参数化体系中的标准结构类别。"),
        "材料" => Some("构件选用的压力容器钢板、锻件、无缝管或防腐衬里材料牌号（如 Q345R、S30408、16MnIII）。"),
        "材料密度" => Some("材料理论密度 ρ（g/cm³），碳钢/低合金钢约 7.85，奥氏体不锈钢约 7.93，直接决定单重核算。"),
        "单重(kg)" | "单重" => Some("按三维几何实体体积与材料理论密度实时核算的单个构件净重，单位 kg。"),
        "处理方式" => Some("复合钢板爆炸/轧制复层或内壁堆焊覆层的工艺类型。"),
        "复(覆)层厚度" => Some("耐蚀不锈钢/镍基复层或堆焊层的名义厚度 δc，单位 mm。"),
        "复(覆)层质量" => Some("按内表面积与复层厚度、密度核算的耐蚀复(覆)层金属净重，单位 kg。"),
        "体积(m³)" | "体积" => Some("构件实体钢材或非金属本体所占体积（用于锻件/钢板消耗与质量核算），单位 m³。"),
        "内容积(m³)" | "内容积" => Some("承压构件内部可容纳工艺介质的几何容积，用于充水试压重及容器划类计算，单位 m³。"),
        "外表面积(m²)" | "外表面积" => Some("构件外露表面积，用于外保温绝热工程量与油漆防腐涂装面积估算，单位 m²。"),
        "涂装总面积(m²)" => Some("裙座内外壁及基础环等全部需涂装防腐区域的合计表面积，单位 m²。"),
        "内表面积(m²)" | "内表面积" => Some("构件内壁接触介质的表面积，用于内衬四氟/胶/PO、酸洗钝化与覆层面积核算，单位 m²。"),
        "快照核对偏差" => Some("导入历史模型自带的重量快照与当前三维实体重算值的偏差百分比，偏差 >3% 时提示复核。"),
        "质心(距起始点)" => Some("构件自身重心距其起始基准端面的轴向距离，用于整机质心汇总与支座反力校核，单位 mm。"),
        "质心(距焊缝线)" => Some("封头重心距直边环焊缝基准面的轴向偏移距离，单位 mm。"),
        "质心(世界XYZ)" => Some("附属件在全局三维世界坐标系中的重心位置 (X, Y, Z)，单位 mm。"),
        "展开尺寸(mm)" | "展开尺寸" => Some("筒体按中性层计算的周向展开下料长度 π×(Di+δn)，或封头按 GB/T 25198 核算的坯料展开径，单位 mm。"),
        "规格描述" => Some("汇总输出至设备总图明细表 (BOM) 与报价清单的标准化工程规格代号。"),
        "原始类型码" => Some("外部工程文件导入时保留的原始构件类型编号，便于对照溯源。"),

        // 封头 / 球罐 / 常压储罐专属属性
        "投料厚度" => Some("封头冷/热冲压或旋压成型前下料坯料钢板的原始名义厚度，单位 mm。"),
        "最小成形厚度" => Some("封头压制成型后任意部位允许的最小实测壁厚（δn 扣除加工减薄量，GB/T 25198），单位 mm。"),
        "直边高度" => Some("封头环向直边段高度 h（切线 T.L. 至环焊缝端面距离，常用 25/40/50 mm），单位 mm。"),
        "封头标准" => Some("封头几何尺寸、公差与成形减薄依据的国家标准号（如 GB/T 25198-2023）。"),
        "球壳内径 Di" => Some("球形储罐球壳公称内径 Di（GB/T 12337），决定球罐几何容积与球皮瓣数，单位 mm。"),
        "名义壁厚 δn" => Some("球壳或承压壳体图样标注的名义壁厚 δn（含腐蚀裕量及钢板负偏差圆整），单位 mm。"),
        "瓜瓣分带" => Some("球罐橘瓣/混合式球壳沿纬度划分的球皮分带方案（GB/T 12337），影响焊缝总长与排板。"),
        "罐底外径 D" => Some("立式常压圆筒形储罐底板最外缘直径（GB 50341），单位 mm。"),
        "中幅/边缘板厚" => Some("常压储罐底板中心中幅板与外圈环形边缘弓形板的名义板厚组合，单位 mm。"),
        "底板坡度 i" => Some("储罐底板由中心向罐壁或相反方向的排水坡度比 i（GB 50341），便于排净沉降。"),
        "罐顶型式" => Some("常压储罐顶部结构形式（固定自支承拱顶、锥顶或网壳顶）。"),
        "内径 / 顶板厚" => Some("储罐顶盖匹配内径 Φ 与顶板钢板名义厚度组合，单位 mm。"),
        "拱(锥)高 H" => Some("拱顶或锥顶中心最高点至罐顶包边角钢基准面的矢高 H，单位 mm。"),

        // 换热器管束与特种附属件
        "管束型式 / 排列" => Some("换热管结构型式（直管/U形管）及管板布管几何排列（正三角形换热紧凑，正方形便于机械清洗）。"),
        "管外径 / 内径" => Some("单根换热管外径 d 与扣除双倍壁厚后的通流内径组合，单位 mm。"),
        "管壁厚 δ(mm)" => Some("单根换热管壁厚 δ，修改后实时更新管内径、管束金属净重与换热计算基础，单位 mm。"),
        "管心距 / 管长" => Some("相邻两根换热管中心距 P（GB/T 151 要求 P ≥ 1.25d）与单根有效换热管长 L，单位 mm。"),
        "限定圆 / 折流板" => Some("布管限定圆直径 DL（壳体内壁留出拉杆/旁路间隙）与壳程弓形折流板数量及切口率。"),
        "拉杆配置" => Some("固定弓形折流板与定距管的拉杆数量及公称直径（GB/T 151），单位 mm。"),
        "支柱数 / 外径" => Some("支承球罐赤道带的钢管支柱根数与钢管外径 Φ，单位 mm。"),
        "球心至底高" => Some("球罐球心中心线至支柱底板基础顶面的垂直高度，用于确定底部净空，单位 mm。"),
        "数量 / 纬度角" => Some("球壳或外壁预焊支耳/卡子的成套数量及所在球面纬度角（°）。"),
        "单件尺寸" => Some("预焊件板件的宽度 × 高度外形尺寸，单位 mm。"),
        "方位角表达式" => Some("多件非均布周向定位方位角列表表达式（如 160*200*240*280）。"),
        "头数 / 覆罩高" => Some("高耸塔器防卡门涡街风振的螺旋破风板条螺旋头数与塔顶覆罩高度 H，单位 mm。"),
        "螺距 / 截面" => Some("螺旋破风板条单圈导程螺距 P 及板条径向宽度 × 厚度截面，单位 mm。"),

        // 整机工程参数（技术特性表）
        "设备位号" => Some("工艺流程图 (P&ID) 及工厂装置中的唯一设备编号（如 V-101、E-208、T-301）。"),
        "设备名称" => Some("设备的工艺功能名称（如卧式扩径换热器、立式衬氟储罐、干熄焦喷淋塔）。"),
        "建设单位" => Some("工程项目所属业主或使用单位名称（输出至技术特性表与图纸标题栏）。"),
        "设计规范" => Some("整台设备遵循的核心压力容器/热交换器/储罐设计制造规范（如 GB/T 150-2024、GB/T 151-2014）。"),
        "壳/管压力(MPa)" => Some("壳程 (A) 与管程 (B) 的设计压力，作为壁厚强度校核、TSG 21 划类与法兰选型基准，单位 MPa。"),
        "壳/管温度(℃)" => Some("壳程 (A) 与管程 (B) 的最高/最低设计金属温度，决定材料许用应力 [σ]^t，单位 ℃。"),
        "腐蚀裕量(mm)" => Some("壳程/管程为抵消介质均匀腐蚀预留的附加壁厚 C2，单位 mm。"),
        "工作介质" => Some("设备内盛装的工艺物料名称及工况特性，用于 TSG 21 毒性/易燃介质分组与内衬防腐选型。"),
        "金属总净重" => Some("整台设备全部主构件、附属件及内件的干燥金属净重总计（不含保温与充液），单位 kg。"),
        "操作总重" => Some("设备正常工作工况下的总重量（金属净重 + 操作液位介质重 + 保温附件），用于土建荷载提资，单位 kg。"),
        "充水试压重" => Some("设备制造完成后充满试验用水进行水压试验时的最大总重量，用于基础与鞍座校核，单位 kg。"),
        "总内容积" => Some("整台设备所有承压腔体的几何内容积之和，决定 TSG 21 容积划类边界，单位 m³。"),
        "整机重心 XYZ" => Some("全机按各构件质量加权计算的三维总重心坐标，用于吊装耳轴布置与双鞍座载荷分配，单位 mm。"),
        _ => None,
    }
}

/// 根据选中的父构件和元件树 4 级子零件名，返回结构化工程详情
#[must_use]
pub fn describe_selected_sub_part(
    doc: &PvDocument,
    parent_id: NodeId,
    sub_name: &str,
    sub_spec: &str,
) -> Option<SubPartInspectorDetail> {
    let (parent_name, parent_material) = if let Some(mc) = doc.find_main(parent_id) {
        (mc.name.clone(), mc.material.clone())
    } else {
        let att = doc.find_attachment(parent_id)?;
        (att.name.clone(), att.material.clone())
    };

    let (category, standard, description) = classify_sub_part(sub_name);
    Some(SubPartInspectorDetail {
        sub_name: sub_name.to_string(),
        category,
        standard,
        description,
        spec_summary: sub_spec.to_string(),
        parent_name,
        parent_material,
    })
}

fn classify_sub_part(sub_name: &str) -> (&'static str, &'static str, &'static str) {
    if sub_name.contains("人孔筒节") {
        (
            "人孔承压筒节",
            "HG/T 21514~21535",
            "连接容器开孔与人孔法兰的检修通道短节，兼顾操作通行空间与开孔强度。",
        )
    } else if sub_name.contains("接管") {
        (
            "承压工艺接管段",
            "GB/T 8163 / GB/T 9948",
            "连接壳体开孔与外部管法兰的无缝钢管短节，决定外伸高度 L1 与内伸深度 L2。",
        )
    } else if sub_name.contains("法兰盖") || sub_name.contains("手孔盖") {
        (
            "法兰盲盖 / 盖板",
            "HG/T 20592 / HG/T 20615",
            "与管口或人孔配对的端面盲板/盖板，用于封闭检修口、备用口或排净口。",
        )
    } else if sub_name.contains("管法兰") || sub_name.contains("法兰本体") || sub_name.contains("视镜法兰") {
        (
            "配对连接法兰",
            "HG/T 20592 / NB/T 47021",
            "承受螺栓预紧力与内压密封载荷的连接法兰盘，密封面型式与公称压力须与管线匹配。",
        )
    } else if sub_name.contains("垫片") {
        (
            "静密封垫片",
            "HG/T 20606 / NB/T 47024",
            "夹紧于配对法兰密封面之间的弹性密封元件，按介质腐蚀性与设计温度选型。",
        )
    } else if sub_name.contains("螺柱") || sub_name.contains("螺栓") {
        (
            "法兰紧固件组",
            "NB/T 47027 / HG/T 20613",
            "成套双头螺柱配双六角螺母及垫圈，用于均匀压紧密封面确保耐压不泄漏。",
        )
    } else if sub_name.contains("补强圈") {
        (
            "壳体开孔补强圈",
            "NB/T 11025 / JB/T 4736",
            "贴焊于壳体开孔周边补偿削弱截面的环形加强板，带 M10 检漏信号孔。",
        )
    } else if sub_name.contains("弯头") {
        (
            "接管引出弯头",
            "GB/T 12459",
            "改变接管出口指向的 90° 长/短半径标准弯头，用于底部排净或定向引出。",
        )
    } else if sub_name.contains("折流板") {
        (
            "壳程弓形折流板组",
            "GB/T 151-2014",
            "支撑换热管束防流体诱导振动，并引导壳程介质横向折流冲刷管束以提高传热系数。",
        )
    } else if sub_name.contains("换热管组") {
        (
            "传热管束阵列",
            "GB/T 151-2014",
            "构成换热器核心传热面积的无缝换热管群，其管径、壁厚与管间距决定传热与压降。",
        )
    } else if sub_name.contains("拉杆") {
        (
            "拉杆与定距管组件",
            "GB/T 151-2014",
            "串联固定所有弓形折流板并保持轴向等间距的拉杆、定距套管及锁紧螺母组。",
        )
    } else if sub_name.contains("管板") || sub_name.contains("管孔") {
        (
            "换热器管板组件",
            "GB/T 151-2014",
            "分隔管/壳程介质并固定全部换热管端部的圆盘锻件及精密钻削管孔阵列。",
        )
    } else if sub_name.contains("螺栓座") {
        (
            "裙座地脚螺栓座",
            "NB/T 47041-2014",
            "由基础环板、压板（盖板）及抗弯竖筋构成，将塔器倾覆弯矩安全传递至地脚螺栓。",
        )
    } else if sub_name.contains("裙座筒体") {
        (
            "塔器支承裙座筒节",
            "NB/T 47041-2014",
            "承受立式塔器自重、风载与地震倾覆力矩的圆筒形或圆锥形支承壳体。",
        )
    } else if sub_name.contains("垫板") {
        (
            "壳体弧形加强垫板",
            "NB/T 47065",
            "焊接在支座/支腿/托架与承压壳体之间的过渡垫板，降低局部弯曲与薄膜应力集中。",
        )
    } else if sub_name.contains("腹板") || sub_name.contains("筋板") {
        (
            "支座承载腹板/筋板",
            "NB/T 47065.1",
            "承受卧式容器竖向与侧向载荷的主竖板及两侧防失稳加强立筋板。",
        )
    } else if sub_name.contains("底板") {
        (
            "接地支承底板",
            "NB/T 47065",
            "与土建混凝土基础接触并开设固定圆孔/滑动长圆地脚孔的承载底板。",
        )
    } else if sub_name.contains("护笼") || sub_name.contains("踏棍") || sub_name.contains("梯梁") {
        (
            "钢直梯安全构件",
            "GB 4053.1 / HG/T 21543",
            "满足化工设备高空检修攀爬安全的钢直梯主梁、踏棍与 >3m 强制安全护笼。",
        )
    } else if sub_name.contains("格栅") || sub_name.contains("托架") || sub_name.contains("护栏") {
        (
            "操作平台钢结构件",
            "HG/T 21543 / GB 4053.3",
            "供操作与检修通行的防滑格栅平台板、壳体悬臂托架及 1050/1200mm 防护栏杆。",
        )
    } else if sub_name.contains("中幅板") || sub_name.contains("边缘弓形板") || sub_name.contains("罐顶板") {
        (
            "常压储罐板件组",
            "GB 50341-2014",
            "按排板图组焊成形的储罐底板或顶盖钢板结构，兼顾底板排水坡度与边缘抗弯。",
        )
    } else if sub_name.contains("球壳") || sub_name.contains("支柱") || sub_name.contains("柱间拉杆") {
        (
            "球形储罐结构子件",
            "GB/T 12337-2014",
            "组成球罐分带压制球壳或赤道抗风抗震柱脚拉杆体系的关键结构件。",
        )
    } else if sub_name.contains("腿柱") || sub_name.contains("支座本体") || sub_name.contains("耳座本体") || sub_name.contains("固定支耳") {
        (
            "容器支承支座本体",
            "NB/T 47065.2~47065.4",
            "承受立式或卧式容器自重、操作载荷与风震弯矩的型钢支腿、支承支座或耳式支座主体。",
        )
    } else if sub_name.contains("手孔筒节") {
        (
            "手孔承压筒节",
            "HG/T 21528~21535",
            "供小型容器清灰、内检与手部检修作业的承压手孔短节。",
        )
    } else if sub_name.contains("视镜玻璃") {
        (
            "视镜光学视窗组件",
            "HG/T 21619 / HG/T 21620",
            "用于在线观察容器内部液位、反应泡沫或喷淋状态的耐压钢化/硼硅视镜玻璃与密封件。",
        )
    } else if sub_name.contains("液位计") || sub_name.contains("引出管") {
        (
            "液位测量仪表组件",
            "HG/T 21584 / HG/T 21592",
            "通过上下工艺引出管与容器连通的磁翻板或玻璃板液位计，用于实时监测介质液位。",
        )
    } else if sub_name.contains("呼吸阀") || sub_name.contains("阻火器") {
        (
            "常压储罐呼吸防爆组件",
            "SY/T 0511 / GB/T 13347",
            "维持常压储罐正负压平衡并在火焰回窜时截断传播的呼吸阀与波纹板阻火器组合。",
        )
    } else if sub_name.contains("安全阀") || sub_name.contains("爆破片") {
        (
            "超压安全泄放装置",
            "TSG 21 / GB/T 12241",
            "当容器超压达到整定压力 Pset 时自动启跳泄压的安全阀或爆破片超压保护装置。",
        )
    } else if sub_name.contains("搅拌") || sub_name.contains("驱动电机") {
        (
            "搅拌传动与混合部件",
            "HG/T 20569 / JB/T 4710",
            "提供反应器内部强制传质与混合动力的顶置驱动机架、搅拌轴与多层桨叶组件。",
        )
    } else if sub_name.contains("破风") || sub_name.contains("覆罩") {
        (
            "塔器防风振破风组件",
            "NB/T 47041-2014",
            "破坏高耸塔器背风面卡门涡街脱落、抑制横向风致共振的螺旋破风板条结构。",
        )
    } else if sub_name.contains("预焊支耳") || sub_name.contains("安装纬带") {
        (
            "球壳/壳体预焊附件",
            "GB/T 12337-2014",
            "在壳体热处理前预焊于外壁的保温、管道或梯台支撑耳板，避免焊后热处理破坏。",
        )
    } else if sub_name.contains("保温支承") || sub_name.contains("环板截面") {
        (
            "保温层支承环组件",
            "HG/T 21506 / GB 50264",
            "沿壳体轴向分段焊接的环形支承板，防止立式设备外保温绝热层因自重滑坠。",
        )
    } else if sub_name.contains("加强圈") {
        (
            "外压壳体加强圈",
            "GB/T 150.3-2024",
            "焊于真空/外压筒体周向的型钢或扁钢加强环，缩短外压计算长度以提高抗失稳能力。",
        )
    } else if sub_name.contains("铭牌") || sub_name.contains("静电接地") {
        (
            "设备铭牌与安全接地",
            "TSG 21 / HG/T 20675",
            "安装特种设备法定铭牌的外伸铭牌座及导除工艺介质静电荷的 M10 接地端子。",
        )
    } else if sub_name.contains("夹套") || sub_name.contains("盘管") {
        (
            "壳体夹套/外盘管换热结构",
            "GB/T 150.3-2024",
            "包覆或螺旋焊于壳体外部用于通入蒸汽/导热油/冷却水的整体夹套或半管盘管传热结构。",
        )
    } else {
        (
            "构件组成子零件",
            "GB/T 150-2024",
            "归属于当前父构件的细部组成零件，双击树节点或点击「详细参数」可调整成套规格。",
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_and_unit_stripped_lookup_returns_specific_meanings() {
        let m1 = lookup_field_meaning("腐蚀裕量(mm)");
        assert!(m1.contains("C2"), "腐蚀裕量释义应提及符号 C2: {m1}");

        let m2 = lookup_field_meaning("单重");
        let m3 = lookup_field_meaning("单重(kg)");
        assert_eq!(m2, m3, "带单位与不带单位的单重字段应命中同一条精确释义");

        let m4 = lookup_field_meaning("最小成形厚度");
        assert!(m4.contains("GB/T 25198"));
    }

    #[test]
    fn fallback_rules_cover_dynamic_and_empty_labels() {
        assert!(lookup_field_meaning("自定义法兰标准号").contains("标准"));
        assert!(lookup_field_meaning("某处壁厚").contains("厚度"));
        assert!(lookup_field_meaning("接管方位角").contains("角度"));
        assert!(lookup_field_meaning("未登记参数X").contains("未登记参数X"));
        assert!(!lookup_field_meaning("").is_empty());
    }

    #[test]
    fn sub_part_detail_resolves_for_preset_and_handles_missing_parent() -> Result<(), &'static str> {
        let doc = pv_model::presets::preset_3e_128_kettle_exchanger();
        let first_nozzle = doc
            .assemblies
            .iter()
            .flat_map(|a| a.main_chain.iter())
            .flat_map(|m| m.attachments.iter())
            .next()
            .ok_or("preset should contain at least one attachment")?;

        let detail = describe_selected_sub_part(&doc, first_nozzle.id, "补强圈", "NB/T 11025 DN150 Q345R")
            .ok_or("expected sub part detail for existing attachment")?;
        assert_eq!(detail.category, "壳体开孔补强圈");
        assert!(detail.standard.contains("11025"));
        assert_eq!(detail.parent_name, first_nozzle.name);

        assert!(describe_selected_sub_part(&doc, 999_999_999, "接管", "").is_none());
        Ok(())
    }

    #[test]
    fn glossary_contains_no_restricted_company_names() {
        let samples = [
            "元件名",
            "元件类型",
            "材料",
            "单重(kg)",
            "设备位号",
            "设计规范",
            "装配点名",
            "补强圈",
            "管法兰",
            "折流板组",
        ];
        for key in samples {
            let text = lookup_field_meaning(key);
            for forbidden in ["高惠", "GHPV", "湖阳"] {
                assert!(
                    !text.contains(forbidden),
                    "释义字段 {key} 不应包含受限公司名称 {forbidden}: {text}"
                );
            }
        }
    }

    #[test]
    fn sub_part_classifier_covers_specialized_attachments() {
        let specialized_cases = [
            ("安全阀", "超压安全泄放装置"),
            ("液位计本体", "液位测量仪表组件"),
            ("搅拌桨叶", "搅拌传动与混合部件"),
            ("螺旋破风板条", "塔器防风振破风组件"),
            ("加强圈截面", "外压壳体加强圈"),
            ("静电接地极", "设备铭牌与安全接地"),
            ("波纹板阻火器", "常压储罐呼吸防爆组件"),
            ("视镜玻璃组件", "视镜光学视窗组件"),
            ("外半管盘管", "壳体夹套/外盘管换热结构"),
            ("型钢腿柱", "容器支承支座本体"),
        ];
        for (name, expected_cat) in specialized_cases {
            let (cat, std_code, desc) = classify_sub_part(name);
            assert_eq!(cat, expected_cat, "子零件「{name}」应命中专属工程分类");
            assert!(!std_code.is_empty());
            assert!(!desc.is_empty());
        }
    }

    #[test]
    fn defaults_and_presets_contain_no_restricted_company_names() {
        let profile = pv_model::EnterpriseProfile::default();
        let db = pv_model::EnterpriseDatabase::default_seed();
        let scheme = pv_viewport::ViewportColorScheme::default();
        let check_texts = [
            profile.company_name.as_str(),
            profile.design_unit.as_str(),
            db.db_name.as_str(),
            scheme.scheme_name.as_str(),
        ];
        for txt in check_texts {
            for forbidden in ["高惠", "GHPV", "湖阳", "新疆湖阳"] {
                assert!(
                    !txt.contains(forbidden),
                    "默认配置文本不应包含受限公司名称 {forbidden}: {txt}"
                );
            }
        }

        let preset_docs = [
            pv_model::presets::preset_3e_128_kettle_exchanger(),
            pv_model::presets::preset_u_tube_exchanger(),
            pv_model::presets::preset_e301_spiral_wound_exchanger(),
            pv_model::presets::preset_aes_floating_head_exchanger(),
            pv_model::presets::preset_v1101_vertical_ptfe_tank(),
            pv_model::presets::preset_y101_spray_tower(),
            pv_model::presets::preset_pressure_transfer_drum_10m3(),
            pv_model::presets::preset_spherical_tank(),
            pv_model::presets::preset_t301_atmospheric_storage_tank(),
            pv_model::presets::preset_s401_industrial_silo(),
        ];
        for doc in preset_docs {
            for forbidden in ["高惠", "GHPV", "湖阳", "新疆湖阳"] {
                assert!(
                    !doc.meta.company_name.contains(forbidden),
                    "预设 {} 不应包含受限公司名称 {forbidden}: {}",
                    doc.meta.equipment_tag,
                    doc.meta.company_name
                );
            }
        }
    }
}
