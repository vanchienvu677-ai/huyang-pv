//! 压力容器工程属性国标/行标中文释义词典与子零件结构化详情描述
//!
//! 为右侧属性栏底部「工程释义条」及左侧元件树 4 级子零件选中详情提供统一的中文专业释义，
//! 遵循 GB/T 150、GB/T 151、GB/T 12337、NB/T 47065、HG/T 20592/20615、TSG 21 等规范。

use pv_model::{Attachment, AttachmentKind, MainComponent, MainComponentKind, NodeId, PvDocument};
use std::borrow::Cow;

/// 子零件选中后的结构化工程详情（用于右侧属性栏详情卡片与独立参数网格）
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
    /// 子零件自身实际材料牌号（未单独指定时继承父构件材料）
    pub material: String,
    /// 来自元件树提取的规格摘要
    pub spec_summary: String,
    /// 所属父构件名称
    pub parent_name: String,
    /// 父构件材料牌号
    pub parent_material: String,
    /// 独立工程规格明细表 `(字段名, 数值/规格)`
    pub rows: Vec<(String, String)>,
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
    if trimmed.contains("坐标")
        || trimmed.contains("定位")
        || trimmed.contains("标高")
        || trimmed.contains("起始")
    {
        return Cow::Borrowed("构件或装配点在三维设备坐标系中的安装定位尺寸，单位 mm。");
    }
    if trimmed.contains("方位角") || trimmed.contains("角度") || trimmed.contains("纬度") {
        return Cow::Borrowed("构件沿容器圆周或球壳表面的角度定位（0°~360°）。");
    }
    if trimmed.contains("直径")
        || trimmed.contains("外径")
        || trimmed.contains("内径")
        || trimmed.contains("限定圆")
    {
        return Cow::Borrowed("构件的径向特征公称或计算直径尺寸，单位 mm。");
    }
    if trimmed.contains("壁厚")
        || trimmed.contains("厚度")
        || trimmed.contains("板厚")
        || trimmed.contains('δ')
    {
        return Cow::Borrowed("受压或结构钢板、无缝管壁的名义或最小成形厚度，单位 mm。");
    }
    if trimmed.contains("长度")
        || trimmed.contains("高度")
        || trimmed.contains("宽度")
        || trimmed.contains("间距")
        || trimmed.contains("螺距")
    {
        return Cow::Borrowed("构件的轴向外形、跨度或排列节距尺寸，单位 mm。");
    }
    if trimmed.contains("数量")
        || trimmed.contains("根数")
        || trimmed.contains("头数")
        || trimmed.contains("分带")
    {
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
        "装配点名" => Some(
            "装配点是容器三维装配的局部坐标系原点；多壳体设备（如重叠换热器、主塔+副罐）可建立多个装配点。",
        ),
        "方位型式" => Some(
            "决定主构件串联的中心轴方向：卧式沿世界 +X 轴从左向右串联；立式沿世界 +Z 轴从下向上串联。",
        ),
        "起始坐标 XYZ (mm)"
        | "起始 X (mm)"
        | "起始 Y (mm)"
        | "起始 Z (mm)"
        | "起始坐标 XYZ(mm)"
        | "起始 X(mm)"
        | "起始 Y(mm)"
        | "起始 Z(mm)" => Some(
            "装配点原点在全局三维坐标系中的起始位置偏移量（X/Y/Z），用于多壳体相对定位，单位 mm。",
        ),
        "所含主构件" => Some("当前装配点主轴链上首尾顺接的承压主体与裙座等主构件数量。"),
        "所含附属件" => Some("挂载在当前装配点各主构件上的接管、支座、管束、内件与梯台总数。"),
        "装配点轴向总长" => Some(
            "当前装配点所有主构件沿中心轴线串联后的总长度（含封头总深、筒体、法兰、裙座），单位 mm。",
        ),
        "最大包络内径" => {
            Some("当前装配点所有主构件的最大公称直径，用于校核设备间通道与自动排布间距，单位 mm。")
        }

        // 通用构件属性
        "元件名" => {
            Some("当前构件在元件树、三维标牌、材料明细表 (BOM) 与工程图导出中的唯一显示名称。")
        }
        "模型颜色" => {
            Some("构件在 3D 视口中的 RGBA 显示颜色；调低不透明度可半透明透视内部管束、塔盘或衬里。")
        }
        "详细参数" => {
            Some("点击「设置」打开该构件的三段式参数对话框与工程示意简图，支持深度参数编辑。")
        }
        "执行标准" => Some(
            "构件遵循的国家/行业设计制造标准（如 GB/T 150、GB/T 25198、NB/T 47021、HG/T 20592 等）。",
        ),
        "元件类型" => Some("当前构件在压力容器三维参数化体系中的标准结构类别。"),
        "材料" => Some(
            "构件选用的压力容器钢板、锻件、无缝管或防腐衬里材料牌号（如 Q345R、S30408、16MnIII）。",
        ),
        "材料密度" => Some(
            "材料理论密度 ρ（g/cm³），碳钢/低合金钢约 7.85，奥氏体不锈钢约 7.93，直接决定单重核算。",
        ),
        "单重(kg)" | "单重" => {
            Some("按三维几何实体体积与材料理论密度实时核算的单个构件净重，单位 kg。")
        }
        "处理方式" => Some("复合钢板爆炸/轧制复层或内壁堆焊覆层的工艺类型。"),
        "复(覆)层厚度" => Some("耐蚀不锈钢/镍基复层或堆焊层的名义厚度 δc，单位 mm。"),
        "复(覆)层质量" => {
            Some("按内表面积与复层厚度、密度核算的耐蚀复(覆)层金属净重，单位 kg。")
        }
        "体积(m³)" | "体积" => {
            Some("构件实体钢材或非金属本体所占体积（用于锻件/钢板消耗与质量核算），单位 m³。")
        }
        "内容积(m³)" | "内容积" => {
            Some("承压构件内部可容纳工艺介质的几何容积，用于充水试压重及容器划类计算，单位 m³。")
        }
        "外表面积(m²)" | "外表面积" => {
            Some("构件外露表面积，用于外保温绝热工程量与油漆防腐涂装面积估算，单位 m²。")
        }
        "涂装总面积(m²)" => {
            Some("裙座内外壁及基础环等全部需涂装防腐区域的合计表面积，单位 m²。")
        }
        "内表面积(m²)" | "内表面积" => {
            Some("构件内壁接触介质的表面积，用于内衬四氟/胶/PO、酸洗钝化与覆层面积核算，单位 m²。")
        }
        "快照核对偏差" => Some(
            "导入历史模型自带的重量快照与当前三维实体重算值的偏差百分比，偏差 >3% 时提示复核。",
        ),
        "质心(距起始点)" => Some(
            "构件自身重心距其起始基准端面的轴向距离，用于整机质心汇总与支座反力校核，单位 mm。",
        ),
        "质心(距焊缝线)" => Some("封头重心距直边环焊缝基准面的轴向偏移距离，单位 mm。"),
        "质心(世界XYZ)" => Some("附属件在全局三维世界坐标系中的重心位置 (X, Y, Z)，单位 mm。"),
        "展开尺寸(mm)" | "展开尺寸" => Some(
            "筒体按中性层计算的周向展开下料长度 π×(Di+δn)，或封头按 GB/T 25198 核算的坯料展开径，单位 mm。",
        ),
        "规格描述" => Some("汇总输出至设备总图明细表 (BOM) 与报价清单的标准化工程规格代号。"),
        "原始类型码" => Some("外部工程文件导入时保留的原始构件类型编号，便于对照溯源。"),

        // 封头 / 球罐 / 常压储罐专属属性
        "投料厚度" => Some("封头冷/热冲压或旋压成型前下料坯料钢板的原始名义厚度，单位 mm。"),
        "最小成形厚度" => Some(
            "封头压制成型后任意部位允许的最小实测壁厚（δn 扣除加工减薄量，GB/T 25198），单位 mm。",
        ),
        "直边高度" => {
            Some("封头环向直边段高度 h（切线 T.L. 至环焊缝端面距离，常用 25/40/50 mm），单位 mm。")
        }
        "封头标准" => {
            Some("封头几何尺寸、公差与成形减薄依据的国家标准号（如 GB/T 25198-2023）。")
        }
        "球壳内径 Di" => {
            Some("球形储罐球壳公称内径 Di（GB/T 12337），决定球罐几何容积与球皮瓣数，单位 mm。")
        }
        "名义壁厚 δn" => {
            Some("球壳或承压壳体图样标注的名义壁厚 δn（含腐蚀裕量及钢板负偏差圆整），单位 mm。")
        }
        "瓜瓣分带" => {
            Some("球罐橘瓣/混合式球壳沿纬度划分的球皮分带方案（GB/T 12337），影响焊缝总长与排板。")
        }
        "罐底外径 D" => Some("立式常压圆筒形储罐底板最外缘直径（GB 50341），单位 mm。"),
        "中幅/边缘板厚" => {
            Some("常压储罐底板中心中幅板与外圈环形边缘弓形板的名义板厚组合，单位 mm。")
        }
        "底板坡度 i" => {
            Some("储罐底板由中心向罐壁或相反方向的排水坡度比 i（GB 50341），便于排净沉降。")
        }
        "罐顶型式" => Some("常压储罐顶部结构形式（固定自支承拱顶、锥顶或网壳顶）。"),
        "内径 / 顶板厚" => Some("储罐顶盖匹配内径 Φ 与顶板钢板名义厚度组合，单位 mm。"),
        "拱(锥)高 H" => Some("拱顶或锥顶中心最高点至罐顶包边角钢基准面的矢高 H，单位 mm。"),

        // 换热器管束与特种附属件
        "管束型式 / 排列" => Some(
            "换热管结构型式（直管/U形管）及管板布管几何排列（正三角形换热紧凑，正方形便于机械清洗）。",
        ),
        "管外径 / 内径" => Some("单根换热管外径 d 与扣除双倍壁厚后的通流内径组合，单位 mm。"),
        "管壁厚 δ(mm)" => {
            Some("单根换热管壁厚 δ，修改后实时更新管内径、管束金属净重与换热计算基础，单位 mm。")
        }
        "管心距 / 管长" => {
            Some("相邻两根换热管中心距 P（GB/T 151 要求 P ≥ 1.25d）与单根有效换热管长 L，单位 mm。")
        }
        "限定圆 / 折流板" => {
            Some("布管限定圆直径 DL（壳体内壁留出拉杆/旁路间隙）与壳程弓形折流板数量及切口率。")
        }
        "拉杆配置" => Some("固定弓形折流板与定距管的拉杆数量及公称直径（GB/T 151），单位 mm。"),
        "支柱数 / 外径" => Some("支承球罐赤道带的钢管支柱根数与钢管外径 Φ，单位 mm。"),
        "球心至底高" => {
            Some("球罐球心中心线至支柱底板基础顶面的垂直高度，用于确定底部净空，单位 mm。")
        }
        "数量 / 纬度角" => Some("球壳或外壁预焊支耳/卡子的成套数量及所在球面纬度角（°）。"),
        "单件尺寸" => Some("预焊件板件的宽度 × 高度外形尺寸，单位 mm。"),
        "方位角表达式" => Some("多件非均布周向定位方位角列表表达式（如 160*200*240*280）。"),
        "头数 / 覆罩高" => {
            Some("高耸塔器防卡门涡街风振的螺旋破风板条螺旋头数与塔顶覆罩高度 H，单位 mm。")
        }
        "螺距 / 截面" => {
            Some("螺旋破风板条单圈导程螺距 P 及板条径向宽度 × 厚度截面，单位 mm。")
        }

        // 鞍座子件及全部主/附构件专属属性
        "所属鞍座" => Some("当前选中的鞍座子件归属的鞍式支座单元与标准系列代号（A/BI/BII）。"),
        "所属父构件" => Some("当前选中子零件所归属的承压主构件或成套附属件单元。"),
        "子件名称" => Some("左侧元件树 4 级子零件结构名称（如垫板、腹板、筋板、底板等）。"),
        "子件材料" => Some("该子零件实际选用的材料牌号（若未单独指定则继承所属父构件材质）。"),
        "垫板材料" => Some("与承压壳体贴焊的弧形加强垫板牌号；工程规范要求与筒体同材质。"),
        "垫板包角" => {
            Some("垫板弧向包覆角度；NB/T 47065.1 规定至少比鞍座包角大 12°（132° 或 162°）。")
        }
        "垫板宽 b4" => Some("鞍座弧形补强垫板的轴向宽度 b4，应大于底板宽度 b1，单位 mm。"),
        "垫板厚度 δ4" => {
            Some("鞍座弧形补强垫板的钢板厚度 δ4，用于降低筒体支承局部弯曲应力，单位 mm。")
        }
        "弧形展开长" => Some("弧形垫板按筒体外径与包角计算的中性层周向展开弧长，单位 mm。"),
        "安装定位(轴向)" => Some("构件或支座中心线距所属父筒体起点的轴向安装坐标，单位 mm。"),
        "安装方位角" => Some("构件沿容器圆周方向的布置角度（底部承重鞍座通常为 180°）。"),
        "腹板材料" => {
            Some("鞍座立式承载腹板选用的碳素结构钢或低合金钢牌号（通常为 Q235B / Q345R）。")
        }
        "腹板厚度 δ2" => {
            Some("承受卧式容器竖向与侧向剪切载荷的鞍座主腹板钢板厚度 δ2，单位 mm。")
        }
        "腹板横向长度 l1" => Some("鞍座腹板沿容器横向支承投影的最大总长 l1，单位 mm。"),
        "鞍座净高 h / 中心高 H" => {
            Some("净高 h 为筒底至底板底面高度，中心高 H=Do/2+h 为容器中心线标高，单位 mm。")
        }
        "腹板方位" => {
            Some("偏心单腹板型式（B 型）相对底板中心线的轴向偏置方向（居左或居右）。")
        }
        "配对包角" => Some("鞍座弧面抱合容器筒体的包角（国标标准系列为 120° 或 150°）。"),
        "筋板材料" => Some("鞍座腹板两侧抗失稳加强立筋板选用的钢板牌号。"),
        "筋板厚度 δ3" => Some("沿轴向垂直焊接于腹板与底板间的加强筋板钢板厚度 δ3，单位 mm。"),
        "筋板宽度 b3" => Some("每侧筋板沿容器轴向伸出腹板边缘的几何宽度 b3，单位 mm。"),
        "筋板配置数量" => Some("按 NB/T 47065.1 公称直径与包角配置的每座立筋板数量。"),
        "匹配鞍座净高 h" => {
            Some("该标准系列鞍座匹配的筒底至底板净高度 h，决定筋板竖向高度，单位 mm。")
        }
        "允许载荷 Q" | "带垫板单座允许载荷" => {
            Some("依据 NB/T 47065.1 查得的单座鞍式支座额定竖向允许支承反力 Q，单位 kN。")
        }
        "底板材料" => Some("直接接触混凝土基础的鞍座地脚承载底板钢板牌号。"),
        "端别形式" => {
            Some("双鞍座卧式容器中固定端（F，标准圆孔）与防热膨胀卡死的滑动端（S，长圆孔）区分。")
        }
        "底板宽 b1 × 长 l1" => {
            Some("鞍座地脚底板的轴向宽度 b1 与横向长度 l1 外形尺寸，单位 mm。")
        }
        "底板厚度 δ1" => Some("鞍座地脚承载底板名义钢板厚度 δ1，单位 mm。"),
        "地脚螺栓规格" => {
            Some("NB/T 47065.1 匹配的底板地脚锚固螺栓孔数及公称螺纹规格（如 M30、4-M36）。")
        }
        "螺栓孔径 d / 孔距 l2" => {
            Some("底板开设地脚螺栓穿孔直径 d 与横向螺栓孔中心间距 l2，单位 mm。")
        }
        "长圆孔长度 l" => {
            Some("滑动端 S 底板允许容器轴向热膨胀自由滑移的长圆孔总长 l，单位 mm。")
        }
        "鞍座总重(含垫板)" => {
            Some("NB/T 47065.1 标准查表给出的单座完整鞍座带垫板参考理论质量，单位 kg。")
        }
        "封头成形方法" => {
            Some("封头制造工艺类型（冷冲压、热冲压、整体旋压、分瓣压制拼焊）。")
        }
        "封头型式" => {
            Some("椭圆封头细分标准型式代号（EHA 以内径为基准 / EHB 以外径为基准，GB/T 25198）。")
        }
        "投料减薄率" => {
            Some("冲压或旋压成型过程中壁厚减薄百分比估算（投料厚度与名义/最小厚度比）。")
        }
        "筒体类型" => Some("圆筒体的坯料加工形式（钢板卷焊筒节 / 热轧或冷拔无缝钢管筒节）。"),
        "锥壳型式" => {
            Some("变径锥壳结构的细部型式（无折边、大端折边、大小端双折边或偏心锥壳）。")
        }
        "法兰标准与型式" => Some(
            "设备法兰或管法兰执行的标准编号与结构型式（WN 对焊 / SO 平焊 / PL 板式 / 甲型 / 乙型）。",
        ),
        "焊接接头系数 φ" => {
            Some("按无损检测 (RT/UT) 比例确定的对接焊缝强度削弱系数 φ（如 1.00 / 0.85）。")
        }
        "热处理状态" => {
            Some("元件或焊后整体执行的消除应力热处理 PWHT / 正火 / 固溶状态说明。")
        }
        "外径 Do / 厚度 δ" => {
            Some("承压平盖或圆形封板的外径尺寸与计算/名义厚度组合，单位 mm。")
        }
        "裙座顶/底直径" => {
            Some("塔器支承裙座上端对接下封头切线的外径与底端圆/锥形扩口外径，单位 mm。")
        }
        "裙座壁厚 / 高度" => {
            Some("裙座筒体名义钢板厚度 δ 与地面基础至切线的支承总高度 H，单位 mm。")
        }
        "基础环外径 / 厚度" => Some(
            "裙座底端接地基础环板的外径 Do 与钢板厚度，用于传递地脚螺栓拉力与压应力，单位 mm。",
        ),
        "地脚螺栓配置" => {
            Some("裙座基础环圆周均布的地脚螺栓数量、螺纹规格与孔中心圆直径 BCD。")
        }
        "螺栓座型式 / 高度" => {
            Some("塔器裙座地脚螺栓座结构（圈座/加筋座/单环板）及筋板高度 A（NB/T 47041）。")
        }
        "螺栓座板厚" => {
            Some("裙座螺栓座筋板 δg、盖板 δc 与垫板 δz 的名义钢板厚度组合，单位 mm。")
        }
        "高温隔热槽" => {
            Some("高温塔器（>300℃）在裙座顶部开设的轴向隔热膨胀槽，减小壳体与裙座温差热应力。")
        }
        "管板外径 / 厚度" => Some("固定/浮头换热器管板圆盘锻件的外径与厚度，单位 mm。"),
        "换热管 / 管心距" => Some("穿过管板的换热管公称外径与相邻管孔中心距 P，单位 mm。"),
        "波数 / 波高 / 波距" => {
            Some("金属波纹管膨胀节的波形数量、波峰高度与相邻波纹中心距，单位 mm。")
        }
        "膨胀节层数" => Some("多波多层金属波纹管单波内的不锈钢薄板层数（GB/T 16749）。"),
        "法兰外径 / 总高" => Some("法兰外圆直径 Do 与含颈部总高度 H，单位 mm。"),
        "密封面 / 公称压力" => {
            Some("法兰密封面型式代号（RF/MFM/TG/RJ）及匹配的 PN/Class 压力等级。")
        }
        "螺栓孔中心圆 BCD" => Some("法兰或基础环上全部螺栓孔中心所在的分度圆直径，单位 mm。"),

        // 整机工程参数（技术特性表）
        "设备位号" => {
            Some("工艺流程图 (P&ID) 及工厂装置中的唯一设备编号（如 V-101、E-208、T-301）。")
        }
        "设备名称" => {
            Some("设备的工艺功能名称（如卧式扩径换热器、立式衬氟储罐、干熄焦喷淋塔）。")
        }
        "建设单位" => Some("工程项目所属业主或使用单位名称（输出至技术特性表与图纸标题栏）。"),
        "设计规范" => Some(
            "整台设备遵循的核心压力容器/热交换器/储罐设计制造规范（如 GB/T 150-2024、GB/T 151-2014）。",
        ),
        "壳/管压力(MPa)" => Some(
            "壳程 (A) 与管程 (B) 的设计压力，作为壁厚强度校核、TSG 21 划类与法兰选型基准，单位 MPa。",
        ),
        "壳/管温度(℃)" => {
            Some("壳程 (A) 与管程 (B) 的最高/最低设计金属温度，决定材料许用应力 [σ]^t，单位 ℃。")
        }
        "腐蚀裕量(mm)" => Some("壳程/管程为抵消介质均匀腐蚀预留的附加壁厚 C2，单位 mm。"),
        "工作介质" => Some(
            "设备内盛装的工艺物料名称及工况特性，用于 TSG 21 毒性/易燃介质分组与内衬防腐选型。",
        ),
        "金属总净重" => {
            Some("整台设备全部主构件、附属件及内件的干燥金属净重总计（不含保温与充液），单位 kg。")
        }
        "操作总重" => Some(
            "设备正常工作工况下的总重量（金属净重 + 操作液位介质重 + 保温附件），用于土建荷载提资，单位 kg。",
        ),
        "充水试压重" => Some(
            "设备制造完成后充满试验用水进行水压试验时的最大总重量，用于基础与鞍座校核，单位 kg。",
        ),
        "总内容积" => {
            Some("整台设备所有承压腔体的几何内容积之和，决定 TSG 21 容积划类边界，单位 m³。")
        }
        "整机重心 XYZ" => Some(
            "全机按各构件质量加权计算的三维总重心坐标，用于吊装耳轴布置与双鞍座载荷分配，单位 mm。",
        ),
        _ => None,
    }
}

/// 根据选中的父构件和元件树 4 级子零件名，返回结构化工程详情（含独立规格明细行）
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
    let (material, rows) = build_sub_part_rows(
        doc,
        parent_id,
        sub_name,
        sub_spec,
        standard,
        &parent_name,
        &parent_material,
    );

    Some(SubPartInspectorDetail {
        sub_name: sub_name.to_string(),
        category,
        standard,
        description,
        material,
        spec_summary: sub_spec.to_string(),
        parent_name,
        parent_material,
        rows,
    })
}

fn find_parent_shell_dn(doc: &PvDocument, att_id: NodeId) -> u32 {
    doc.assemblies
        .iter()
        .flat_map(|a| a.main_chain.iter())
        .find(|m| m.attachments.iter().any(|x| x.id == att_id))
        .map(|m| m.kind.end_diameter_mm().round() as u32)
        .filter(|&dn| dn > 0)
        .unwrap_or(1200)
}

fn lookup_nozzle_flange(
    flange_spec: &pv_model::NozzleFlangeSpec,
    pn_mpa: f64,
    dn_mm: f64,
) -> Option<&'static pv_standards::UnifiedFlangeRecord> {
    let std_enum = if flange_spec.standard.contains("20623A") {
        pv_standards::FlangeStandard::Hgt20623A_2009
    } else if flange_spec.standard.contains("20623B") {
        pv_standards::FlangeStandard::Hgt20623B_2009
    } else if flange_spec.standard.contains("20615") {
        pv_standards::FlangeStandard::Hgt20615_2009
    } else {
        pv_standards::FlangeStandard::Hgt20592_2009
    };
    let ft_enum = if flange_spec.flange_type.contains("SO") {
        pv_standards::FlangeType::SlipOn
    } else if flange_spec.flange_type.contains("PL") {
        pv_standards::FlangeType::PlateWeld
    } else if flange_spec.flange_type.contains("LWN") {
        pv_standards::FlangeType::LongWeldNeck
    } else {
        pv_standards::FlangeType::WeldNeck
    };
    let pressure = flange_spec
        .class_rating
        .map(f64::from)
        .unwrap_or(pn_mpa * 10.0);
    pv_standards::StandardsCatalog::find_flange(std_enum, ft_enum, pressure, dn_mm.round())
}

fn build_sub_part_rows(
    doc: &PvDocument,
    parent_id: NodeId,
    sub_name: &str,
    sub_spec: &str,
    default_std: &'static str,
    parent_name: &str,
    parent_material: &str,
) -> (String, Vec<(String, String)>) {
    if let Some(att) = doc.find_attachment(parent_id) {
        return build_attachment_sub_part_rows(doc, att, sub_name, sub_spec, default_std);
    }
    if let Some(mc) = doc.find_main(parent_id) {
        return build_main_sub_part_rows(doc, mc, sub_name, sub_spec, default_std);
    }
    (
        parent_material.to_string(),
        vec![
            ("子件名称".to_string(), sub_name.to_string()),
            ("所属父构件".to_string(), parent_name.to_string()),
            ("执行标准".to_string(), default_std.to_string()),
            ("材料".to_string(), parent_material.to_string()),
            ("规格描述".to_string(), sub_spec.to_string()),
        ],
    )
}

fn push_row(rows: &mut Vec<(String, String)>, key: impl Into<String>, val: impl Into<String>) {
    rows.push((key.into(), val.into()));
}

fn build_attachment_sub_part_rows(
    doc: &PvDocument,
    att: &Attachment,
    sub_name: &str,
    sub_spec: &str,
    default_std: &'static str,
) -> (String, Vec<(String, String)>) {
    let mut rows = Vec::new();
    match &att.kind {
        AttachmentKind::Saddle {
            axial_offset_mm,
            center_height_mm,
            wrap_angle_deg,
            width_mm,
            spec,
        } => {
            let dn = find_parent_shell_dn(doc, att.id);
            let stype = if spec.saddle_type.trim().is_empty() {
                "BI"
            } else {
                spec.saddle_type.trim()
            };
            let wrap_u = if *wrap_angle_deg >= 135.0 { 150 } else { 120 };
            let rec = pv_standards::StandardsCatalog::find_saddle(stype, wrap_u, dn);
            let std_code = rec.map(|r| r.standard).unwrap_or("NB/T 47065.1-2018");
            let rmat = if spec.repad_material.trim().is_empty() {
                att.material.clone()
            } else {
                spec.repad_material.trim().to_string()
            };

            push_row(&mut rows, "子件名称", sub_name);
            push_row(
                &mut rows,
                "所属鞍座",
                format!("{} ({stype}型 · DN{dn})", att.name),
            );
            push_row(&mut rows, "执行标准", std_code);

            if sub_name.contains("垫板") {
                let repad_angle = wrap_angle_deg + 12.0;
                let arc_len = std::f64::consts::PI * f64::from(dn) * repad_angle / 360.0;
                push_row(&mut rows, "垫板材料", &rmat);
                push_row(
                    &mut rows,
                    "垫板包角",
                    format!("{repad_angle:.0}° (主包角 {wrap_angle_deg:.0}° + 12°)"),
                );
                push_row(
                    &mut rows,
                    "垫板宽 b4",
                    rec.map(|r| format!("{:.0} mm", r.repad_width))
                        .unwrap_or_else(|| format!("{:.0} mm", width_mm + 40.0)),
                );
                push_row(
                    &mut rows,
                    "垫板厚度 δ4",
                    rec.map(|r| format!("{:.1} mm", r.repad_thickness))
                        .unwrap_or_else(|| "10.0 mm (估算)".to_string()),
                );
                push_row(&mut rows, "弧形展开长", format!("{arc_len:.0} mm"));
                push_row(
                    &mut rows,
                    "安装定位(轴向)",
                    format!("{axial_offset_mm:.0} mm"),
                );
                push_row(&mut rows, "安装方位角", format!("{:.0}°", spec.angle_deg));
                if let Some(r) = rec {
                    push_row(
                        &mut rows,
                        "带垫板单座允许载荷",
                        format!("{:.0} kN", r.allowable_load_kn),
                    );
                }
                return (rmat, rows);
            }

            if sub_name.contains("腹板") {
                let h_net = rec
                    .map(|r| r.axis_height_h)
                    .unwrap_or_else(|| (center_height_mm - f64::from(dn) * 0.5).max(150.0));
                let web_pos = if spec.web_on_left {
                    "居左偏移"
                } else {
                    "居右偏移"
                };
                push_row(&mut rows, "腹板材料", &att.material);
                push_row(
                    &mut rows,
                    "腹板厚度 δ2",
                    rec.map(|r| format!("{:.1} mm", r.web_thickness_s1))
                        .unwrap_or_else(|| "12.0 mm (估算)".to_string()),
                );
                push_row(
                    &mut rows,
                    "腹板横向长度 l1",
                    rec.map(|r| format!("{:.0} mm", r.base_plate_width_b2))
                        .unwrap_or_else(|| format!("{:.0} mm", f64::from(dn) * 0.85)),
                );
                push_row(
                    &mut rows,
                    "鞍座净高 h / 中心高 H",
                    format!("h={h_net:.0} / H={center_height_mm:.0} mm"),
                );
                push_row(&mut rows, "腹板方位", web_pos);
                push_row(&mut rows, "配对包角", format!("{wrap_angle_deg:.0}°"));
                push_row(
                    &mut rows,
                    "安装定位(轴向)",
                    format!("{axial_offset_mm:.0} mm"),
                );
                if let Some(r) = rec {
                    push_row(
                        &mut rows,
                        "允许载荷 Q",
                        format!("{:.0} kN", r.allowable_load_kn),
                    );
                }
                return (att.material.clone(), rows);
            }

            if sub_name.contains("筋板") {
                let rib_cnt = if dn >= 1600 {
                    "6~8 块（每侧 3~4 块）"
                } else {
                    "4 块（每侧 2 块）"
                };
                push_row(&mut rows, "筋板材料", &att.material);
                push_row(
                    &mut rows,
                    "筋板厚度 δ3",
                    rec.map(|r| format!("{:.1} mm", r.rib_thickness_s3))
                        .unwrap_or_else(|| "10.0 mm (估算)".to_string()),
                );
                push_row(
                    &mut rows,
                    "筋板宽度 b3",
                    rec.map(|r| {
                        format!(
                            "{:.0} mm (腹板双侧)",
                            ((r.base_plate_len_b1 - r.web_thickness_s1) * 0.5).max(50.0)
                        )
                    })
                    .unwrap_or_else(|| format!("{:.0} mm", width_mm * 0.45)),
                );
                push_row(&mut rows, "筋板配置数量", rib_cnt);
                push_row(
                    &mut rows,
                    "匹配鞍座净高 h",
                    rec.map(|r| format!("{:.0} mm", r.axis_height_h))
                        .unwrap_or_else(|| {
                            format!(
                                "{:.0} mm",
                                (center_height_mm - f64::from(dn) * 0.5).max(150.0)
                            )
                        }),
                );
                push_row(&mut rows, "配对包角", format!("{wrap_angle_deg:.0}°"));
                if let Some(r) = rec {
                    push_row(
                        &mut rows,
                        "允许载荷 Q",
                        format!("{:.0} kN", r.allowable_load_kn),
                    );
                }
                return (att.material.clone(), rows);
            }

            // 鞍座底板
            let end_kind = if spec.is_sliding {
                "滑动端 (S) · 开长圆孔"
            } else {
                "固定端 (F) · 标准圆孔"
            };
            push_row(&mut rows, "底板材料", &att.material);
            push_row(&mut rows, "端别形式", end_kind);
            push_row(
                &mut rows,
                "底板宽 b1 × 长 l1",
                rec.map(|r| {
                    format!(
                        "{:.0} × {:.0} mm",
                        r.base_plate_len_b1, r.base_plate_width_b2
                    )
                })
                .unwrap_or_else(|| format!("b1={width_mm:.0} mm")),
            );
            push_row(
                &mut rows,
                "底板厚度 δ1",
                rec.map(|r| format!("{:.1} mm", r.base_thickness_s2))
                    .unwrap_or_else(|| "18.0 mm (估算)".to_string()),
            );
            if let Some(r) = rec {
                push_row(&mut rows, "地脚螺栓规格", r.bolt_spec);
                push_row(
                    &mut rows,
                    "螺栓孔径 d / 孔距 l2",
                    format!("Φ{:.0} mm @ l2={:.0} mm", r.bolt_hole_dia, r.bolt_spacing_b),
                );
                push_row(
                    &mut rows,
                    "长圆孔长度 l",
                    if spec.is_sliding {
                        format!("{:.0} mm", r.slot_length_l)
                    } else {
                        "无（固定端标准圆孔）".to_string()
                    },
                );
                push_row(
                    &mut rows,
                    "鞍座总重(含垫板)",
                    format!("{:.1} kg", r.weight_kg),
                );
            } else {
                push_row(&mut rows, "鞍座宽度 b1", format!("{width_mm:.0} mm"));
                push_row(
                    &mut rows,
                    "安装定位(轴向)",
                    format!("{axial_offset_mm:.0} mm"),
                );
            }
            return (att.material.clone(), rows);
        }
        AttachmentKind::Nozzle {
            dn_mm,
            projection_mm,
            wall_thickness_mm,
            axial_offset_mm,
            angle_deg,
            pn_mpa,
            is_manhole,
            flange_spec,
            ..
        } => {
            let fmat = flange_spec.effective_flange_material(&att.material);
            let rmat = flange_spec.effective_repad_material(&att.material);
            let rec = lookup_nozzle_flange(flange_spec, *pn_mpa, *dn_mm);
            let p_str = flange_spec.pressure_display(*pn_mpa);

            push_row(&mut rows, "子件名称", sub_name);
            push_row(&mut rows, "所属父构件", &att.name);

            if sub_name.contains("人孔筒节") || sub_name.contains("接管") {
                push_row(
                    &mut rows,
                    "执行标准",
                    if *is_manhole {
                        "HG/T 21514~21535"
                    } else {
                        "GB/T 8163 / GB/T 9948"
                    },
                );
                push_row(&mut rows, "材料", &att.material);
                push_row(&mut rows, "公称通径 DN", format!("DN{dn_mm:.0}"));
                push_row(
                    &mut rows,
                    "管子壁厚 δn",
                    format!("{wall_thickness_mm:.1} mm"),
                );
                if let Some(r) = rec {
                    if let Some(pipe_od) = r.pipe_od {
                        push_row(&mut rows, "匹配钢管外径", format!("Φ{pipe_od:.1} mm"));
                    }
                }
                push_row(&mut rows, "外伸高度 L1", format!("{projection_mm:.0} mm"));
                push_row(
                    &mut rows,
                    "内伸深度 L2",
                    format!("{:.0} mm", flange_spec.internal_projection_mm),
                );
                push_row(
                    &mut rows,
                    "轴向偏移 / 方位角",
                    format!("{axial_offset_mm:.0} mm / {angle_deg:.1}°"),
                );
                return (att.material.clone(), rows);
            }
            if sub_name.contains("管法兰") {
                push_row(&mut rows, "执行标准", flange_spec.full_standard_citation());
                push_row(&mut rows, "材料", fmat);
                push_row(&mut rows, "法兰型式", &flange_spec.flange_type);
                push_row(&mut rows, "公称通径 DN", format!("DN{dn_mm:.0}"));
                push_row(&mut rows, "公称压力 / 等级", &p_str);
                push_row(&mut rows, "密封面型式", &flange_spec.facing);
                if let Some(r) = rec {
                    push_row(&mut rows, "法兰外径 Do", format!("{:.1} mm", r.flange_od));
                    push_row(
                        &mut rows,
                        "螺栓孔中心圆 BCD",
                        format!("{:.1} mm", r.bolt_circle),
                    );
                    let total_height = r
                        .total_height
                        .map_or_else(|| "待核".to_string(), |height| format!("{height:.1}"));
                    push_row(
                        &mut rows,
                        "法兰厚度 C / 总高 H",
                        format!("{:.1} / {} mm", r.flange_thickness, total_height),
                    );
                    push_row(
                        &mut rows,
                        "配对螺栓",
                        format!(
                            "{} × {} (孔 Φ{:.0})",
                            r.bolt_count, r.bolt_spec, r.bolt_hole_dia
                        ),
                    );
                }
                return (fmat.to_string(), rows);
            }
            if sub_name.contains("垫片") {
                let gasket_std = if flange_spec.is_class_series() {
                    "HG/T 20627~20632 (Class系列)"
                } else {
                    "HG/T 20606~20612 (PN系列)"
                };
                push_row(&mut rows, "执行标准", gasket_std);
                push_row(&mut rows, "公称通径 DN", format!("DN{dn_mm:.0}"));
                push_row(&mut rows, "公称压力 / 等级", &p_str);
                push_row(&mut rows, "配对密封面", &flange_spec.facing);
                push_row(&mut rows, "推荐材质", "柔性石墨复合垫 / 缠绕垫");
                if let Some(r) = rec {
                    if let (Some(pipe_od), Some(rf_diameter)) = (r.pipe_od, r.rf_diameter) {
                        push_row(
                            &mut rows,
                            "参考定位直径",
                            format!("内径≈{pipe_od:.0} / 突面 d={rf_diameter:.0} mm"),
                        );
                    }
                }
                return ("柔性石墨复合垫".to_string(), rows);
            }
            if sub_name.contains("螺柱") || sub_name.contains("螺栓") {
                let bolt_std = if flange_spec.is_class_series() {
                    "HG/T 20634 / HG/T 20635"
                } else {
                    "HG/T 20613 / NB/T 47027"
                };
                push_row(&mut rows, "执行标准", bolt_std);
                push_row(
                    &mut rows,
                    "配对通径与压力",
                    format!("DN{dn_mm:.0}  {p_str}"),
                );
                if let Some(r) = rec {
                    push_row(&mut rows, "紧固件规格", &r.bolt_spec);
                    push_row(
                        &mut rows,
                        "成套数量",
                        format!("{} 套（含双头螺柱+2螺母）", r.bolt_count),
                    );
                    push_row(
                        &mut rows,
                        "螺栓孔径 / 中心圆",
                        format!("Φ{:.0} mm  BCD={:.0} mm", r.bolt_hole_dia, r.bolt_circle),
                    );
                } else {
                    push_row(&mut rows, "规格描述", sub_spec);
                }
                push_row(&mut rows, "建议材质", "35CrMoA / 25Cr2MoVA");
                return ("35CrMoA".to_string(), rows);
            }
            if sub_name.contains("法兰盖") {
                push_row(&mut rows, "执行标准", flange_spec.full_standard_citation());
                push_row(&mut rows, "材料", fmat);
                push_row(&mut rows, "公称通径 DN", format!("DN{dn_mm:.0}"));
                push_row(&mut rows, "公称压力 / 等级", &p_str);
                push_row(&mut rows, "密封面型式", &flange_spec.facing);
                if let Some(r) = rec {
                    push_row(&mut rows, "盲盖外径 Do", format!("{:.1} mm", r.flange_od));
                    push_row(
                        &mut rows,
                        "配对螺栓",
                        format!("{} × {}", r.bolt_count, r.bolt_spec),
                    );
                }
                if *is_manhole && !flange_spec.manhole_open_dir.trim().is_empty() {
                    push_row(&mut rows, "回转盖开启方向", &flange_spec.manhole_open_dir);
                }
                return (fmat.to_string(), rows);
            }
            if sub_name.contains("补强圈") {
                push_row(&mut rows, "执行标准", "NB/T 11025-2022 / JB/T 4736");
                push_row(&mut rows, "补强圈材料", rmat);
                push_row(&mut rows, "匹配接管通径", format!("DN{dn_mm:.0}"));
                push_row(
                    &mut rows,
                    "接管壁厚 δn",
                    format!("{wall_thickness_mm:.1} mm"),
                );
                push_row(&mut rows, "检漏信号孔", "M10 通气信号孔");
                return (rmat.to_string(), rows);
            }
            if sub_name.contains("弯头") {
                push_row(&mut rows, "执行标准", "GB/T 12459-2017");
                push_row(&mut rows, "材料", &att.material);
                push_row(
                    &mut rows,
                    "公称通径 × 壁厚",
                    format!("DN{dn_mm:.0} × {wall_thickness_mm:.1} mm"),
                );
                push_row(
                    &mut rows,
                    "弯曲半径类型",
                    format!("90° {} 弯头", flange_spec.elbow_radius_kind),
                );
                push_row(
                    &mut rows,
                    "出口朝向角",
                    format!("{:.0}°", flange_spec.elbow_orient_deg),
                );
                return (att.material.clone(), rows);
            }
        }
        AttachmentKind::TubeBundle {
            bundle_kind,
            layout_pattern,
            tube_od_mm,
            tube_wall_thickness_mm,
            pitch_mm,
            length_mm,
            outer_limit_dia_mm,
            baffle_count,
            baffle_cut_ratio,
            tie_rod_count,
            tie_rod_dia_mm,
            ..
        } => {
            let wt =
                pv_model::effective_tube_wall_thickness_mm(*tube_od_mm, *tube_wall_thickness_mm);
            push_row(&mut rows, "子件名称", sub_name);
            push_row(&mut rows, "所属管束", &att.name);
            push_row(&mut rows, "执行标准", "GB/T 151-2014");
            push_row(&mut rows, "材料", &att.material);
            if sub_name.contains("折流板") {
                push_row(
                    &mut rows,
                    "折流板数量",
                    format!("{baffle_count} 块弓形折流板"),
                );
                push_row(
                    &mut rows,
                    "缺口率",
                    format!("{:.0}%", baffle_cut_ratio * 100.0),
                );
                push_row(
                    &mut rows,
                    "外包络圆 DL",
                    format!("{outer_limit_dia_mm:.0} mm"),
                );
                push_row(
                    &mut rows,
                    "匹配换热管",
                    format!("Φ{tube_od_mm:.1} @ P={pitch_mm:.1} mm"),
                );
            } else if sub_name.contains("拉杆") {
                push_row(&mut rows, "拉杆根数", format!("{tie_rod_count} 根"));
                push_row(
                    &mut rows,
                    "拉杆公称直径",
                    format!("Φ{tie_rod_dia_mm:.0} mm"),
                );
                push_row(
                    &mut rows,
                    "定距管长度区间",
                    format!("总长 {length_mm:.0} mm / 均分 {} 跨", baffle_count + 1),
                );
            } else {
                push_row(
                    &mut rows,
                    "管束型式 / 排列",
                    format!("{} / {}", bundle_kind.label(), layout_pattern.label()),
                );
                push_row(
                    &mut rows,
                    "换热管外径 × 壁厚",
                    format!("Φ{tube_od_mm:.1} × {wt:.1} mm"),
                );
                push_row(
                    &mut rows,
                    "管心距 P / 管长 L",
                    format!("P={pitch_mm:.1} mm  L={length_mm:.0} mm"),
                );
                push_row(
                    &mut rows,
                    "布管限定圆 DL",
                    format!("{outer_limit_dia_mm:.0} mm"),
                );
            }
            return (att.material.clone(), rows);
        }
        AttachmentKind::SupportLeg {
            leg_type,
            count,
            leg_height_mm,
            section_size_mm,
            axial_offset_mm,
            start_angle_deg,
            ..
        } => {
            push_row(&mut rows, "子件名称", sub_name);
            push_row(&mut rows, "所属支腿组", &att.name);
            push_row(&mut rows, "执行标准", "NB/T 47065.2-2018");
            push_row(&mut rows, "材料", &att.material);
            push_row(
                &mut rows,
                "支腿型式 / 数量",
                format!("{} × {count} 根", leg_type.label()),
            );
            if sub_name.contains("垫板") {
                push_row(
                    &mut rows,
                    "用途说明",
                    "焊接于下封头/筒体连接处的弧形加强垫板",
                );
            } else if sub_name.contains("底板") {
                push_row(&mut rows, "连接结构", "含接地底板、筋板及基础地脚螺栓孔");
            } else {
                push_row(
                    &mut rows,
                    "型材规格尺寸",
                    format!("Φ/{section_size_mm:.0} mm"),
                );
                push_row(&mut rows, "支腿总高度 H", format!("{leg_height_mm:.0} mm"));
            }
            push_row(
                &mut rows,
                "定位标高 / 起始角",
                format!("{axial_offset_mm:.0} mm / {start_angle_deg:.0}°"),
            );
            return (att.material.clone(), rows);
        }
        AttachmentKind::BracketSupport {
            count,
            support_height_mm,
            base_width_mm,
            axial_offset_mm,
            start_angle_deg,
            ..
        } => {
            push_row(&mut rows, "子件名称", sub_name);
            push_row(&mut rows, "所属支座组", &att.name);
            push_row(&mut rows, "执行标准", "NB/T 47065.4-2018");
            push_row(&mut rows, "材料", &att.material);
            push_row(&mut rows, "成套数量", format!("{count} 座均布"));
            push_row(
                &mut rows,
                "支座高度 H",
                format!("{support_height_mm:.0} mm"),
            );
            push_row(&mut rows, "底板宽度", format!("{base_width_mm:.0} mm"));
            push_row(
                &mut rows,
                "定位标高 / 起始角",
                format!("{axial_offset_mm:.0} mm / {start_angle_deg:.0}°"),
            );
            return (att.material.clone(), rows);
        }
        AttachmentKind::Platform {
            elevation_mm,
            start_angle_deg,
            sweep_angle_deg,
            width_mm,
            guardrail_height_mm,
            is_horizontal_vessel,
        } => {
            let bracket_count = ((sweep_angle_deg / 35.0).ceil() as u32).clamp(2, 16);
            push_row(&mut rows, "子件名称", sub_name);
            push_row(&mut rows, "所属平台", &att.name);
            push_row(&mut rows, "执行标准", "HG/T 21543 / GB 4053.3");
            push_row(&mut rows, "材料", &att.material);
            push_row(
                &mut rows,
                "平台布置形式",
                if *is_horizontal_vessel {
                    "卧式容器顶部平台"
                } else {
                    "立式容器环形/扇形平台"
                },
            );
            push_row(&mut rows, "安装标高 EL", format!("{elevation_mm:.0} mm"));
            push_row(
                &mut rows,
                "方位范围",
                format!("{start_angle_deg:.0}° ~ 跨度 {sweep_angle_deg:.0}°"),
            );
            push_row(
                &mut rows,
                "走道宽 / 护栏高",
                format!("{width_mm:.0} / {guardrail_height_mm:.0} mm"),
            );
            if sub_name.contains("托架") {
                push_row(
                    &mut rows,
                    "托架组数量",
                    format!("{bracket_count} 副（含垫板与M16螺栓）"),
                );
            }
            return (att.material.clone(), rows);
        }
        AttachmentKind::Ladder {
            start_elevation_mm,
            end_elevation_mm,
            angle_deg,
            width_mm,
            is_spiral,
            has_safety_cage,
            ..
        } => {
            let climb_h = (end_elevation_mm - start_elevation_mm).abs().max(300.0);
            let rung_count = (climb_h / 300.0).ceil() as u32;
            push_row(&mut rows, "子件名称", sub_name);
            push_row(&mut rows, "所属梯子", &att.name);
            push_row(&mut rows, "执行标准", "GB 4053.1 / HG/T 21543");
            push_row(&mut rows, "材料", &att.material);
            push_row(
                &mut rows,
                "梯型",
                if *is_spiral {
                    "螺旋盘梯"
                } else {
                    "垂直钢直梯"
                },
            );
            push_row(
                &mut rows,
                "起止标高",
                format!("EL{start_elevation_mm:.0} ~ EL{end_elevation_mm:.0} mm"),
            );
            push_row(
                &mut rows,
                "梯宽 / 方位角",
                format!("{width_mm:.0} mm / {angle_deg:.0}°"),
            );
            if sub_name.contains("踏棍") {
                push_row(
                    &mut rows,
                    "踏棍配置",
                    format!("{rung_count} 根 Φ20 节距300mm"),
                );
            } else if sub_name.contains("护笼") {
                let hoop_count = ((climb_h - 2000.0).max(600.0) / 800.0).ceil() as u32 + 1;
                push_row(
                    &mut rows,
                    "安全护笼",
                    format!("{hoop_count} 道护笼箍 + 6根竖杆"),
                );
            } else {
                push_row(
                    &mut rows,
                    "带安全护笼",
                    if *has_safety_cage { "是" } else { "否" },
                );
            }
            return (att.material.clone(), rows);
        }
        AttachmentKind::SphereColumns {
            count,
            column_od_mm,
            drop_height_mm,
        } => {
            push_row(&mut rows, "子件名称", sub_name);
            push_row(&mut rows, "所属支柱组", &att.name);
            push_row(&mut rows, "执行标准", "GB/T 12337-2014");
            push_row(&mut rows, "材料", &att.material);
            push_row(&mut rows, "支柱根数", format!("{count} 根赤道均布"));
            push_row(&mut rows, "钢管外径 Φ", format!("{column_od_mm:.0} mm"));
            push_row(&mut rows, "球心至底高 H", format!("{drop_height_mm:.0} mm"));
            return (att.material.clone(), rows);
        }
        _ => {}
    }

    push_row(&mut rows, "子件名称", sub_name);
    push_row(&mut rows, "所属父构件", &att.name);
    push_row(&mut rows, "执行标准", default_std);
    push_row(&mut rows, "材料", &att.material);
    if !sub_spec.is_empty() {
        push_row(&mut rows, "规格描述", sub_spec);
    }
    (att.material.clone(), rows)
}

fn build_main_sub_part_rows(
    doc: &PvDocument,
    mc: &MainComponent,
    sub_name: &str,
    sub_spec: &str,
    default_std: &'static str,
) -> (String, Vec<(String, String)>) {
    let mut rows = Vec::new();
    let extra = doc.get_main_extra_meta(mc.id);
    push_row(&mut rows, "子件名称", sub_name);
    push_row(&mut rows, "所属主构件", &mc.name);
    push_row(&mut rows, "材料", &mc.material);

    match &mc.kind {
        MainComponentKind::Skirt {
            top_diameter_mm,
            bottom_diameter_mm,
            thickness_mm,
            height_mm,
            overlap_bottom_head,
            base_ring_od_mm,
            base_ring_thickness_mm,
            anchor_bolt_count,
            anchor_bolt_size,
            anchor_bolt_circle_mm,
            chair_spec,
        } => {
            push_row(&mut rows, "执行标准", "NB/T 47041-2014");
            if sub_name.contains("螺栓座") {
                push_row(
                    &mut rows,
                    "螺栓座型式 / 高度",
                    format!(
                        "{} / A={:.0} mm",
                        chair_spec.chair_type, chair_spec.rib_height_mm
                    ),
                );
                push_row(
                    &mut rows,
                    "基础环外径 / 厚度",
                    format!("Do={base_ring_od_mm:.0} mm  δ={base_ring_thickness_mm:.0} mm"),
                );
                push_row(
                    &mut rows,
                    "地脚螺栓配置",
                    format!(
                        "{anchor_bolt_count}-{anchor_bolt_size}  BCD={anchor_bolt_circle_mm:.0} mm"
                    ),
                );
                push_row(
                    &mut rows,
                    "螺栓座板厚",
                    format!(
                        "筋δg={:.0} / 盖δc={:.0} / 垫δz={:.0} mm",
                        chair_spec.rib_thickness_mm,
                        chair_spec.cap_thickness_mm,
                        chair_spec.pad_thickness_mm
                    ),
                );
                push_row(
                    &mut rows,
                    "盖板与基础环同宽",
                    if chair_spec.same_cap_width {
                        "是"
                    } else {
                        "否"
                    },
                );
            } else {
                push_row(
                    &mut rows,
                    "裙座顶/底直径",
                    format!("Φ{top_diameter_mm:.0} / Φ{bottom_diameter_mm:.0} mm"),
                );
                push_row(
                    &mut rows,
                    "裙座壁厚 / 高度",
                    format!("δ={thickness_mm:.1} mm  H={height_mm:.0} mm"),
                );
                push_row(
                    &mut rows,
                    "下封头套入搭接",
                    if *overlap_bottom_head {
                        "是（搭接焊）"
                    } else {
                        "否（对接焊）"
                    },
                );
                push_row(
                    &mut rows,
                    "高温隔热槽",
                    if chair_spec.has_thermal_slot {
                        "开设轴向隔热槽"
                    } else {
                        "常规无开槽"
                    },
                );
            }
        }
        MainComponentKind::EquipmentFlange {
            inner_diameter_mm,
            outer_diameter_mm,
            height_mm,
            bolt_count,
            facing,
            pn_mpa,
            flipped,
        } => {
            push_row(
                &mut rows,
                "执行标准",
                if !extra.flange_standard.trim().is_empty() {
                    extra.flange_standard.as_str()
                } else {
                    "NB/T 47021~47023-2012"
                },
            );
            if sub_name.contains("螺柱") || sub_name.contains("螺栓") {
                push_row(
                    &mut rows,
                    "配对通径与压力",
                    format!("DN{inner_diameter_mm:.0}  PN{pn_mpa:.1}"),
                );
                let bolt_text = if !extra.flange_bolt_spec.trim().is_empty() {
                    format!("{bolt_count} 套 {} 紧固件", extra.flange_bolt_spec)
                } else {
                    format!("{bolt_count} 套配对双头螺柱及螺母")
                };
                push_row(&mut rows, "紧固件规格", bolt_text);
                if extra.flange_bcd_mm > 0.0 {
                    push_row(
                        &mut rows,
                        "螺栓孔中心圆 BCD",
                        format!("{:.0} mm", extra.flange_bcd_mm),
                    );
                }
                push_row(&mut rows, "推荐材质", "35CrMoA / 25Cr2MoVA");
            } else {
                if !extra.flange_type_label.trim().is_empty() {
                    push_row(&mut rows, "法兰型式", &extra.flange_type_label);
                }
                push_row(
                    &mut rows,
                    "法兰内径 Di / 外径 Do",
                    format!("{inner_diameter_mm:.0} / {outer_diameter_mm:.0} mm"),
                );
                push_row(&mut rows, "法兰总高 H", format!("{height_mm:.0} mm"));
                push_row(
                    &mut rows,
                    "密封面 / 公称压力",
                    format!("{facing}  PN{pn_mpa:.1}"),
                );
                push_row(
                    &mut rows,
                    "装配朝向",
                    if *flipped {
                        "反向（法兰盘朝终止端）"
                    } else {
                        "正向（法兰盘朝起始端）"
                    },
                );
            }
        }
        MainComponentKind::Tubesheet {
            outer_diameter_mm,
            thickness_mm,
            tube_od_mm,
            tube_pitch_mm,
            hole_count,
        } => {
            push_row(&mut rows, "执行标准", "GB/T 151-2014");
            if sub_name.contains("管孔") {
                push_row(
                    &mut rows,
                    "换热管外径 / 管心距",
                    format!("Φ{tube_od_mm:.1} / P={tube_pitch_mm:.1} mm"),
                );
                push_row(&mut rows, "管孔总数", format!("{hole_count} 孔"));
                push_row(&mut rows, "管板外径", format!("{outer_diameter_mm:.0} mm"));
            } else {
                push_row(
                    &mut rows,
                    "管板外径 Do",
                    format!("{outer_diameter_mm:.0} mm"),
                );
                push_row(&mut rows, "管板厚度 δ", format!("{thickness_mm:.1} mm"));
                push_row(&mut rows, "配对钻孔数量", format!("{hole_count} 孔"));
            }
        }
        MainComponentKind::TankBottom {
            diameter_mm,
            plate_thickness_mm,
            annular_ring_thickness_mm,
            slope_ratio,
        } => {
            push_row(&mut rows, "执行标准", "GB 50341-2014");
            push_row(&mut rows, "罐底外径 D", format!("{diameter_mm:.0} mm"));
            if sub_name.contains("边缘") {
                push_row(
                    &mut rows,
                    "边缘弓形板厚 δ",
                    format!("{annular_ring_thickness_mm:.1} mm"),
                );
            } else {
                push_row(
                    &mut rows,
                    "中幅板厚 δ",
                    format!("{plate_thickness_mm:.1} mm"),
                );
            }
            push_row(&mut rows, "底板排水坡度 i", format!("{slope_ratio:.3}"));
        }
        MainComponentKind::TankRoof {
            diameter_mm,
            thickness_mm,
            roof_kind,
            rise_height_mm,
        } => {
            push_row(&mut rows, "执行标准", "GB 50341-2014");
            push_row(&mut rows, "罐顶型式", roof_kind.label());
            push_row(
                &mut rows,
                "罐顶内径 / 顶板厚",
                format!("Φ{diameter_mm:.0} × {thickness_mm:.1} mm"),
            );
            push_row(&mut rows, "拱(锥)高 H", format!("{rise_height_mm:.0} mm"));
        }
        MainComponentKind::SphereShell {
            inner_diameter_mm,
            thickness_mm,
            petal_bands,
        } => {
            push_row(&mut rows, "执行标准", "GB/T 12337-2014");
            push_row(
                &mut rows,
                "球壳内径 Di",
                format!("{inner_diameter_mm:.0} mm"),
            );
            push_row(&mut rows, "名义壁厚 δn", format!("{thickness_mm:.1} mm"));
            push_row(&mut rows, "瓜瓣分带方案", format!("{petal_bands} 带"));
        }
        _ => {
            push_row(&mut rows, "执行标准", default_std);
            if !sub_spec.is_empty() {
                push_row(&mut rows, "规格描述", sub_spec);
            }
        }
    }

    (mc.material.clone(), rows)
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
    } else if sub_name.contains("管法兰")
        || sub_name.contains("法兰本体")
        || sub_name.contains("视镜法兰")
    {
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
    } else if sub_name.contains("护笼") || sub_name.contains("踏棍") || sub_name.contains("梯梁")
    {
        (
            "钢直梯安全构件",
            "GB 4053.1 / HG/T 21543",
            "满足化工设备高空检修攀爬安全的钢直梯主梁、踏棍与 >3m 强制安全护笼。",
        )
    } else if sub_name.contains("格栅") || sub_name.contains("托架") || sub_name.contains("护栏")
    {
        (
            "操作平台钢结构件",
            "HG/T 21543 / GB 4053.3",
            "供操作与检修通行的防滑格栅平台板、壳体悬臂托架及 1050/1200mm 防护栏杆。",
        )
    } else if sub_name.contains("中幅板")
        || sub_name.contains("边缘弓形板")
        || sub_name.contains("罐顶板")
    {
        (
            "常压储罐板件组",
            "GB 50341-2014",
            "按排板图组焊成形的储罐底板或顶盖钢板结构，兼顾底板排水坡度与边缘抗弯。",
        )
    } else if sub_name.contains("球壳")
        || sub_name.contains("支柱")
        || sub_name.contains("柱间拉杆")
    {
        (
            "球形储罐结构子件",
            "GB/T 12337-2014",
            "组成球罐分带压制球壳或赤道抗风抗震柱脚拉杆体系的关键结构件。",
        )
    } else if sub_name.contains("腿柱")
        || sub_name.contains("支座本体")
        || sub_name.contains("耳座本体")
        || sub_name.contains("固定支耳")
    {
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
    fn sub_part_detail_resolves_for_preset_and_handles_missing_parent() -> Result<(), &'static str>
    {
        let doc = pv_model::presets::preset_3e_128_kettle_exchanger();
        let first_nozzle = doc
            .assemblies
            .iter()
            .flat_map(|a| a.main_chain.iter())
            .flat_map(|m| m.attachments.iter())
            .next()
            .ok_or("preset should contain at least one attachment")?;

        let detail =
            describe_selected_sub_part(&doc, first_nozzle.id, "补强圈", "NB/T 11025 DN150 Q345R")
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

    #[test]
    fn saddle_sub_parts_report_distinct_specs_for_all_four_components() -> Result<(), &'static str>
    {
        let doc = pv_model::presets::preset_3e_128_kettle_exchanger();
        let saddle = doc
            .assemblies
            .iter()
            .flat_map(|a| a.main_chain.iter())
            .flat_map(|m| m.attachments.iter())
            .find(|a| matches!(a.kind, AttachmentKind::Saddle { .. }))
            .ok_or("preset should contain at least one Saddle attachment")?;

        let pad = describe_selected_sub_part(&doc, saddle.id, "垫板", "")
            .ok_or("expected detail for saddle pad")?;
        let web = describe_selected_sub_part(&doc, saddle.id, "腹板", "")
            .ok_or("expected detail for saddle web")?;
        let rib = describe_selected_sub_part(&doc, saddle.id, "筋板", "")
            .ok_or("expected detail for saddle rib")?;
        let base = describe_selected_sub_part(&doc, saddle.id, "底板", "")
            .ok_or("expected detail for saddle baseplate")?;

        assert!(pad.rows.iter().any(|(k, _)| k == "垫板宽 b4"));
        assert!(pad.rows.iter().any(|(k, _)| k == "垫板厚度 δ4"));
        assert!(web.rows.iter().any(|(k, _)| k == "腹板厚度 δ2"));
        assert!(web.rows.iter().any(|(k, _)| k == "鞍座净高 h / 中心高 H"));
        assert!(rib.rows.iter().any(|(k, _)| k == "筋板厚度 δ3"));
        assert!(rib.rows.iter().any(|(k, _)| k == "筋板配置数量"));
        assert!(base.rows.iter().any(|(k, _)| k == "底板宽 b1 × 长 l1"));
        assert!(base.rows.iter().any(|(k, _)| k == "底板厚度 δ1"));
        assert_ne!(pad.rows, web.rows);
        assert_ne!(web.rows, rib.rows);
        assert_ne!(rib.rows, base.rows);
        Ok(())
    }
}
