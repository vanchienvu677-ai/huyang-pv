//! 压力容器附属件枚举与规格定义（接管/鞍座/支座/吊耳/管束/平台/梯子/内件等）

use crate::specs::{NozzleFlangeSpec, SaddleDetailSpec, StiffeningRingSection};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
// 通用小枚举已搬迁至独立解耦模块（第 2C 批），此处转发保持旧引用路径不变
pub use crate::attachments_decoupled::{
    AxialDatum, JacketKind, SafetyReliefKind, nameplate_standoff_from_insulation,
};

/// 附属件类型（寄生于父主构件上，父动子随）
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub enum AttachmentKind {
    /// 工艺接管 / 人孔（带法兰盘、补强圈与 3D 位号标注）
    Nozzle {
        /// 公称直径 DN（mm）
        dn_mm: f64,
        /// 接管外伸高度（mm，从壳体中心轴算起）
        projection_mm: f64,
        /// 接管壁厚（mm）
        wall_thickness_mm: f64,
        /// 轴向偏移（mm，距父主构件起点）
        axial_offset_mm: f64,
        /// 周向方位角（度，0°=正上方/+Z或+Y，顺时针）
        angle_deg: f64,
        /// 是否带补强圈
        has_repad: bool,
        /// 公称压力（MPa）
        pn_mpa: f64,
        /// 是否为人孔
        is_manhole: bool,
        /// 管法兰选型规格（标准/型式/密封面/Class等级，旧版 .pvdoc 自动回退 HG/T 20592-2009 WN RF）
        #[serde(default)]
        flange_spec: NozzleFlangeSpec,
    },
    /// 卧式容器鞍座（双腹板/底板/筋板/垫板）
    Saddle {
        /// 轴向位置（mm，距父主构件起点）
        axial_offset_mm: f64,
        /// 鞍座中心高（mm，容器中心到地脚底板）
        center_height_mm: f64,
        /// 包角（度，常用 120°）
        wrap_angle_deg: f64,
        /// 鞍座宽度（mm）
        width_mm: f64,
        /// NB/T 47065.1 鞍座系列、固定/滑动端与垫板材料细部
        #[serde(default)]
        spec: SaddleDetailSpec,
    },
    /// 立式耳座（成组均布）
    SupportLug {
        /// 轴向安装高度（mm）
        axial_offset_mm: f64,
        /// 耳座数量（通常 2 / 4）
        count: u32,
        /// 起始方位角（度）
        start_angle_deg: f64,
        /// 是否采用长圆孔（防附塔换热器热膨胀卡死）
        slotted_hole: bool,
    },
    /// 换热器管束阵列（支持固定管板 / U 形管，GPU Instancing 极速渲染与独立抽芯）
    TubeBundle {
        /// 管束类型（固定管板 / U 形管）
        #[serde(default)]
        bundle_kind: TubeBundleKind,
        /// 布管排列形式（30°正三角 / 60°转角三角 / 90°正方 / 45°转角正方）
        #[serde(default)]
        layout_pattern: TubeLayoutPattern,
        /// 换热管外径（mm，如 19 / 25）
        tube_od_mm: f64,
        /// 换热管壁厚（mm，如 2.0 / 2.5；<= 0 时按 GB/T 151 自动推导默认壁厚）
        #[serde(default)]
        tube_wall_thickness_mm: f64,
        /// 管心距（mm，如 25 / 32）
        pitch_mm: f64,
        /// 直管段长度（mm）
        length_mm: f64,
        /// 布管限定圆直径（mm）
        outer_limit_dia_mm: f64,
        /// 折流板数量
        baffle_count: u32,
        /// 弓形折流板缺口率（默认 0.25，GB/T 151 常用 0.20~0.35）
        #[serde(default = "default_baffle_cut_ratio")]
        baffle_cut_ratio: f64,
        /// 拉杆数量（默认 6）
        #[serde(default = "default_tie_rod_count")]
        tie_rod_count: u32,
        /// 拉杆直径（mm，默认 12.0）
        #[serde(default = "default_tie_rod_dia_mm")]
        tie_rod_dia_mm: f64,
        /// 管程分程隔板槽道数（0=单管程，1=双管程，2=四管程）
        #[serde(default)]
        pass_partition_lanes: u32,
        /// U 形管最小弯曲半径（mm，GB/T 151-2026 要求 >= 2 * d_o）
        #[serde(default)]
        u_bend_min_radius_mm: f64,
        /// 轴向起点偏移（mm）
        axial_start_mm: f64,
        /// 中心圆禁布直径（mm，0.0 表示不启用中心圆禁布）
        #[serde(default)]
        center_exclude_dia_mm: f64,
        /// 手动删除的换热管孔位索引（对应基础网格顺序，U 形管成对联动）
        #[serde(default)]
        disabled_tube_indices: Vec<usize>,
        /// 手动转为拉杆的孔位索引（非空时 3D 实体直接按指定孔位生成拉杆与定距管）
        #[serde(default)]
        tie_rod_tube_indices: Vec<usize>,
        /// 换热器总成组 ID（管板 / 管束 / 管箱同组同值，联动重算与整体拆装口径；None=未编组）
        #[serde(default)]
        hx_assembly_group_id: Option<String>,
    },
    /// 球罐赤道支柱组
    SphereColumns {
        /// 支柱数量
        count: u32,
        /// 支柱外径（mm）
        column_od_mm: f64,
        /// 支柱底端距球心高度（mm）
        drop_height_mm: f64,
    },
    /// 外加强圈
    StiffeningRing {
        /// 轴向位置（mm）
        axial_offset_mm: f64,
        /// 圈高（mm）
        height_mm: f64,
        /// 圈厚（mm）
        thickness_mm: f64,
        /// 型钢截面、规格型号与内外侧安装配置
        #[serde(default)]
        section: StiffeningRingSection,
    },
    /// 塔器/卧式操作平台（HG/T 21543，含格栅走道、1050mm 护栏与支耳托架）
    Platform {
        /// 平台标高（mm，距父主构件起点）
        elevation_mm: f64,
        /// 起始方位角（度）
        start_angle_deg: f64,
        /// 平台包角（度，如 120°/180°/360°）
        sweep_angle_deg: f64,
        /// 走道净宽（mm，常用 900）
        width_mm: f64,
        /// 护栏高度（mm，常用 1050）
        guardrail_height_mm: f64,
        /// 是否为卧式容器顶部平台
        #[serde(default)]
        is_horizontal_vessel: bool,
    },
    /// 直梯 / 储罐螺旋盘梯（GB 4053）
    Ladder {
        /// 起始标高（mm）
        start_elevation_mm: f64,
        /// 终止标高（mm）
        end_elevation_mm: f64,
        /// 安装方位角（度）
        angle_deg: f64,
        /// 梯宽（mm，直梯常用 450，盘梯常用 750）
        width_mm: f64,
        /// 是否为储罐外沿螺旋盘梯
        #[serde(default)]
        is_spiral: bool,
        /// 是否带安全护笼
        #[serde(default)]
        has_safety_cage: bool,
        /// 是否设置与个体防护装备配合使用的防坠器。
        #[serde(default)]
        has_fall_arrester: bool,
        /// 直梯梯间平台标高，采用与起止标高相同的设备基准，单位 mm。
        #[serde(default)]
        intermediate_platform_elevations_mm: Vec<f64>,
        /// 选定的直梯或盘梯安全标准。
        #[serde(default)]
        standard_code: String,
    },
    /// 球罐/容器外壁预焊件组（保温钉、平台支耳、吊耳等成组沿纬圈布置）
    PreWeldClip {
        /// 沿周向均布数量
        count: u32,
        /// 布置纬度角（度，赤道为 0°，正值偏上、负值偏下）
        latitude_deg: f64,
        /// 预焊件板宽（mm）
        clip_width_mm: f64,
        /// 预焊件板高（mm）
        clip_height_mm: f64,
        /// 指定方位角列表（度，参考底模「角度表达式」如 `160*200*240*280`）；为空时按 `count` 周向均布。
        /// 非空时 `count` 应等于本列表长度（弹窗提交时保证）
        #[serde(default)]
        azimuths_deg: Vec<f64>,
    },
    /// 立式容器 A/C 型支腿（NB/T 47065.2，参考底模 4.3g）
    SupportLeg {
        /// 支腿型式（A型角钢/钢管支腿 / C型槽钢重型支腿）
        #[serde(default)]
        leg_type: LegType,
        /// 支腿数量（常用 3 / 4）
        count: u32,
        /// 支腿总高度（mm，底板到安装基准）
        leg_height_mm: f64,
        /// 型材规格尺寸（钢管外径或槽钢高度 mm，如 114 / 140 / 168）
        section_size_mm: f64,
        /// 轴向安装位置（mm）
        axial_offset_mm: f64,
        /// 起始方位角（度）
        start_angle_deg: f64,
        /// 是否带补强垫板
        #[serde(default = "default_true")]
        has_repad: bool,
    },
    /// 吊耳 / 轴耳 / 顶板吊耳（HG/T 21574，参考底模 4.3i / 4.4c-d）
    LiftingLug {
        /// 吊耳型式（板式侧吊耳 / 轴耳 / 塔顶吊耳）
        #[serde(default)]
        lug_kind: LiftingLugKind,
        /// 数量（通常 2 / 4）
        count: u32,
        /// 额定起重量（t）
        rated_load_ton: f64,
        /// 轴向安装位置（mm）
        axial_offset_mm: f64,
        /// 起始方位角（度）
        start_angle_deg: f64,
        /// 外伸长度（mm）
        projection_mm: f64,
        /// 吊索与铅垂线夹角 θ（度，0 表示垂直起吊；HG/T 21574 校核载荷 F_d = K₁K₂Qg / cos(θ)）
        #[serde(default)]
        sling_angle_deg: f64,
        /// 吊装设备公称直径 DN（mm，0 表示未填写；表 9.0.2 注 L₂/C 计算输入）
        #[serde(default)]
        device_dn_mm: f64,
        /// 吊耳安装处封头名义厚度 δ（mm，缺省 16 与弹窗新建默认一致）
        #[serde(default = "default_lug_head_thk_mm")]
        head_thk_mm: f64,
        /// 吊孔配合销轴直径 d₁（mm，0 表示未填写；A.1.3-6 挤压校核输入）
        #[serde(default)]
        pin_shaft_dia_mm: f64,
        /// 吊耳安装封头型式索引（0=标准椭圆 1=半球 2=其他，与弹窗选项一致）
        #[serde(default)]
        head_kind_idx: usize,
    },
    /// 视镜（圆形带颈 / 长圆形液位视镜，HG/T 21619~21620）
    SightGlass {
        /// 视镜型式
        #[serde(default)]
        glass_kind: SightGlassKind,
        /// 公称通径 DN（mm，如 80 / 100 / 150）
        dn_mm: f64,
        /// 长圆形视窗有效长度（mm，圆形为 0）
        slot_length_mm: f64,
        /// 外伸高度（mm，从容器中心轴算起）
        projection_mm: f64,
        /// 轴向偏移（mm）
        axial_offset_mm: f64,
        /// 周向方位角（度）
        angle_deg: f64,
        /// 公称压力（MPa）
        pn_mpa: f64,
        /// 视镜玻璃材质（硼硅玻璃 / 钢化硼硅玻璃 / 石英玻璃）
        #[serde(default)]
        glass_material: String,
        /// 视镜法兰 / 压紧环材质（留空表示沿用元件材料）
        #[serde(default)]
        flange_material: String,
    },
    /// 塔盘 / 填料层 / 丝网除沫器（参考底模 4.4e-g）
    TowerInternal {
        /// 塔内件类型
        #[serde(default)]
        internal_kind: TowerInternalKind,
        /// 起始标高（mm，距父主构件起点）
        axial_start_mm: f64,
        /// 层数或段数
        layer_count: u32,
        /// 板间距或分段间距（mm）
        tray_spacing_mm: f64,
        /// 单层厚度或填料床层高度（mm）
        layer_thickness_mm: f64,
        /// 塔内件外径（mm）
        diameter_mm: f64,
        /// 塔盘起始编号（参考底模「起始编号」，第 1 层塔盘的图面编号）
        #[serde(default = "default_tray_start_no")]
        tray_start_no: u32,
        /// 塔盘编号增加值（参考底模「编号增加值」，可为负表示自上而下递减编号）
        #[serde(default = "default_tray_no_step")]
        tray_no_step: i32,
        /// 支撑圈宽度 W（mm，塔盘固定圈宽；0 表示未配置不单独建圈）
        #[serde(default)]
        support_ring_width_mm: f64,
        /// 支撑圈厚度 T（mm）
        #[serde(default)]
        support_ring_thickness_mm: f64,
        /// 降液板厚度 G（mm；0 表示按内置默认绘制）
        #[serde(default)]
        downcomer_thickness_mm: f64,
        /// 填料材质 / 规格型号（规整填料牌号或散堆填料名称，仅填料层使用）
        #[serde(default)]
        packing_material: String,
        /// 填料堆积密度（kg/m³；0 表示按内置默认估算重量）
        #[serde(default)]
        packing_bulk_density_kg_m3: f64,
    },
    /// 铭牌座与静电接地极（TSG 21-2016 强制标配；旧档兼容变体，加载后由
    /// `migrate_legacy_attachments` 无损拆分为独立铭牌支架与独立静电接地板）
    NameplateAndGround {
        /// 轴向安装位置（mm）
        axial_offset_mm: f64,
        /// 周向方位角（度）
        angle_deg: f64,
        /// 保温层厚度（mm，决定铭牌支架外伸高度）
        insulation_thickness_mm: f64,
        /// 是否成套配静电接地极（M10 铜/不锈钢接地端子）
        #[serde(default = "default_true")]
        has_ground_lug: bool,
    },
    /// 独立设备铭牌支架（与静电接地板彻底解耦，TSG 21-2016 / JB/T 4711）
    NameplateBracket {
        /// 轴向安装位置（mm）
        axial_offset_mm: f64,
        /// 周向方位角（度）
        angle_deg: f64,
        /// 保温层厚度（mm，外伸为 0 时按此自动推导）
        insulation_thickness_mm: f64,
        /// 支架立板宽度（mm，默认 200；可选标准幅面 200×140 / 210×140）
        #[serde(default = "crate::attachments_decoupled::default_nameplate_plate_width_mm")]
        plate_width_mm: f64,
        /// 支架立板高度（mm，默认 140）
        #[serde(default = "crate::attachments_decoupled::default_nameplate_plate_height_mm")]
        plate_height_mm: f64,
        /// 支架外伸总长（mm，0 表示自动 = 保温厚度 + 40 焊脚余量，上限 260）
        #[serde(default)]
        standoff_mm: f64,
        /// 轴向定位基准（父构件起点 / 封头切线）
        #[serde(default)]
        axial_datum: AxialDatum,
    },
    /// 独立静电接地板（SH/T 3097-2017 4.4.4：板 ≥50×δ10，有效长 60/110；螺栓 ≥M10，双孔 φ11 为工程核定）
    GroundLug {
        /// 轴向安装位置（mm，与铭牌支架完全独立）
        axial_offset_mm: f64,
        /// 起始周向方位角（度，多块沿圆周均布）
        angle_deg: f64,
        /// 接地板数量（默认 2；设备直径 ≥2.5 m 或容积 ≥50 m³ 时不少于 2 处）
        #[serde(default = "crate::attachments_decoupled::default_ground_lug_count")]
        count: u32,
        /// 有效伸出长度（mm，默认 110 保温型 / 小型无保温 60）
        #[serde(default = "crate::attachments_decoupled::default_ground_lug_effective_length_mm")]
        effective_length_mm: f64,
        /// 板宽（mm，默认 50）
        #[serde(default = "crate::attachments_decoupled::default_ground_lug_plate_width_mm")]
        plate_width_mm: f64,
        /// 板厚（mm，默认 10）
        #[serde(default = "crate::attachments_decoupled::default_ground_lug_plate_thickness_mm")]
        plate_thickness_mm: f64,
        /// 接地螺栓规格（默认 M10×30，要求 ≥M10，双孔 φ11）
        #[serde(default = "crate::attachments_decoupled::default_ground_lug_bolt_spec")]
        bolt_spec: String,
        /// 保温层厚度（mm，> 0 时板有效伸出按保温型加长）
        #[serde(default)]
        insulation_thickness_mm: f64,
        /// 轴向定位基准（父构件起点 / 封头切线）
        #[serde(default)]
        axial_datum: AxialDatum,
    },
    /// 磁翻板 / 玻璃板液位计（HG/T 21584-2016）
    LevelGauge {
        /// 上下引出管公称直径 DN（mm，常用 20 / 25）
        dn_mm: f64,
        /// 上下管口中心距 L（mm，常用 800 / 1200 / 1500）
        center_distance_mm: f64,
        /// 外伸距离（mm，从容器中心轴算起）
        projection_mm: f64,
        /// 下管口轴向标高（mm）
        axial_offset_mm: f64,
        /// 周向方位角（度）
        angle_deg: f64,
        /// 公称压力（MPa）
        pn_mpa: f64,
        /// true=磁翻板液位计，false=玻璃板液位计
        #[serde(default = "default_true")]
        is_magnetic: bool,
        /// 是否配排污阀（下引出管底部排净）
        #[serde(default)]
        has_drain_valve: bool,
        /// 是否配蒸汽伴热 / 夹套（防冻防结晶）
        #[serde(default)]
        has_heat_tracing: bool,
        /// 是否配远传变送器（磁翻板远传 / 液位变送输出）
        #[serde(default)]
        has_remote_transmitter: bool,
    },
    /// 手孔 / 回转盖快开手孔（HG/T 21514~21535）
    Handhole {
        /// 公称通径 DN（mm，常用 150 / 200 / 250）
        dn_mm: f64,
        /// 外伸高度（mm，从容器中心轴算起）
        projection_mm: f64,
        /// 轴向偏移（mm）
        axial_offset_mm: f64,
        /// 周向方位角（度）
        angle_deg: f64,
        /// 公称压力（MPa）
        pn_mpa: f64,
        /// 是否为回转盖快开结构
        #[serde(default = "default_true")]
        is_quick_open: bool,
    },
    /// 保温支承圈 / 保温钉组（HG/T 20583-2020）
    InsulationSupportRing {
        /// 首圈轴向起始位置（mm）
        axial_start_mm: f64,
        /// 支承圈数量
        ring_count: u32,
        /// 圈间距（mm，常用 2500~3000）
        ring_spacing_mm: f64,
        /// 支承圈外伸宽度（mm，常用 60~100）
        ring_width_mm: f64,
        /// 支承圈厚度（mm，常用 6~8）
        ring_thickness_mm: f64,
    },
    /// 塔器防风振螺旋破风板 / 三头螺旋抗风板（NB/T 47041）
    HelicalStrake {
        /// 螺旋起始轴向偏移（mm，相对所属筒节底端，可为负值以向下跨筒节）
        axial_start_mm: f64,
        /// 螺旋覆罩总高度（mm）
        height_mm: f64,
        /// 螺距（mm，单圈上升高度）
        pitch_mm: f64,
        /// 螺旋头数（常用 3 条，沿圆周 120° 均布）
        starts: u32,
        /// 破风板外伸宽度（mm，如 160）
        width_mm: f64,
        /// 破风板厚度（mm，如 10）
        thickness_mm: f64,
        /// 起始方位角（度）
        start_angle_deg: f64,
    },
    /// 入口防冲板 / 破涡器 / 液体分布管（GB/T 151 / HG/T 20583）
    InternalBaffleOrPipe {
        /// 内部防冲/导流件型式
        #[serde(default)]
        baffle_kind: InternalBaffleKind,
        /// 轴向安装位置（mm）
        axial_offset_mm: f64,
        /// 对应接管方位角（度）
        angle_deg: f64,
        /// 特征尺寸（防冲板边长/破涡器通径/分布管长，mm）
        size_mm: f64,
        /// 板厚或管壁厚（mm）
        thickness_mm: f64,
    },
    /// 支承式支座（NB/T 47065.4-2018，补齐 .1/.2/.3/.4 支座全族）
    BracketSupport {
        /// 支座数量（常用 3 / 4）
        count: u32,
        /// 支座高度（mm，底板到安装基准）
        support_height_mm: f64,
        /// 底板宽度（mm，常用 200~320）
        base_width_mm: f64,
        /// 轴向安装基准（mm）
        axial_offset_mm: f64,
        /// 起始方位角（度）
        start_angle_deg: f64,
        /// 是否带弧形补强垫板
        #[serde(default = "default_true")]
        has_repad: bool,
    },
    /// 安全阀 / 爆破片超压泄放装置（TSG 21-2016 / GB/T 12243 / GB/T 567）
    SafetyReliefDevice {
        /// 泄放装置型式
        #[serde(default)]
        device_kind: SafetyReliefKind,
        /// 进口公称通径 DN（mm，常用 25 / 50 / 80）
        dn_mm: f64,
        /// 出口公称通径 DN（mm；0 表示未配置，可按标准表推荐值回填）
        #[serde(default)]
        outlet_dn_mm: f64,
        /// 整定压力 / 爆破压力（MPa）
        set_pressure_mpa: f64,
        /// 爆破片独立爆破压力（MPa，串联成套/单装爆破片时填写；None=沿用整定压力口径）
        #[serde(default)]
        burst_pressure_mpa: Option<f64>,
        /// 泄放装置供货成套模式（默认未指定，消费端按 device_kind 推导，旧档零语义漂移）
        #[serde(default)]
        relief_supply_mode: crate::attachments_decoupled::ReliefSupplyMode,
        /// 外伸高度（mm，从容器中心轴算起）
        projection_mm: f64,
        /// 轴向偏移（mm）
        axial_offset_mm: f64,
        /// 周向方位角（度）
        angle_deg: f64,
        /// 轴向定位基准（父构件起点 / 封头切线）
        #[serde(default)]
        axial_datum: AxialDatum,
    },
    /// 整体夹套 / 外半管螺旋盘管 / 蜂窝夹套（NB/T 47003.1 / HG/T 20583）
    ExternalJacketOrCoil {
        /// 夹套/盘管型式
        #[serde(default)]
        jacket_kind: JacketKind,
        /// 起始轴向位置（mm）
        axial_start_mm: f64,
        /// 夹套/盘管覆盖总长（mm）
        jacket_length_mm: f64,
        /// 夹套间隙或半管公称直径（mm，如 50 / 80 / 100）
        gap_or_pipe_dn_mm: f64,
        /// 整体夹套径向间隙（mm；None=未拆分，沿用 gap_or_pipe_dn_mm 口径）
        #[serde(default)]
        jacket_radial_gap_mm: Option<f64>,
        /// 外半管公称直径（mm；None=未拆分，沿用 gap_or_pipe_dn_mm 口径）
        #[serde(default)]
        half_pipe_dn_mm: Option<f64>,
        /// 夹套或半管壁厚（mm）
        wall_thickness_mm: f64,
        /// 半管螺旋螺距（mm，整体夹套可忽略）
        coil_pitch_mm: f64,
    },
    /// 顶置搅拌器总成（机架 + 搅拌轴 + 多层桨叶，HG/T 20569-2013）
    AgitatorAssembly {
        /// 搅拌轴直径（mm，常用 50 / 65 / 80）
        shaft_diameter_mm: f64,
        /// 搅拌轴插入深度（mm）
        shaft_length_mm: f64,
        /// 桨叶外径（mm）
        impeller_diameter_mm: f64,
        /// 桨叶层数（1~4）
        impeller_stages: u32,
        /// 驱动电机功率（kW）
        motor_power_kw: f64,
        /// 安装法兰轴向位置（mm）
        axial_mount_mm: f64,
    },
    /// 呼吸阀 + 阻火器组件（SY/T 0511 / GB/T 13347-2010）
    BreatherAndArrestor {
        /// 公称通径 DN（mm，常用 100 / 150 / 200）
        dn_mm: f64,
        /// 出口（呼出侧）公称通径 DN（mm；0 表示与进口同径）
        #[serde(default)]
        outlet_dn_mm: f64,
        /// 外伸高度（mm，从容器中心轴算起）
        projection_mm: f64,
        /// 轴向偏移（mm）
        axial_offset_mm: f64,
        /// 周向方位角（度）
        angle_deg: f64,
        /// 是否成套配阻火器
        #[serde(default = "default_true")]
        has_flame_arrestor: bool,
        /// 轴向定位基准（父构件起点 / 封头切线）
        #[serde(default)]
        axial_datum: AxialDatum,
    },
    /// 牺牲阳极防腐块组（GB/T 4948-2002 / SY/T 0019）
    CathodicAnode {
        /// 阳极块总数
        count: u32,
        /// 单块阳极长度（mm，常用 500）
        anode_length_mm: f64,
        /// 单块阳极净重（kg，常用 12 / 16 / 22）
        unit_weight_kg: f64,
        /// 起始轴向位置（mm）
        axial_start_mm: f64,
        /// 轴向布设间距（mm）
        axial_spacing_mm: f64,
    },
    /// 排净口 / 放空口 / 虹吸取样口组件（HG/T 20583-2020）
    DrainAndVentSet {
        /// 公称通径 DN（mm，常用 25 / 40 / 50）
        dn_mm: f64,
        /// 出口侧公称通径 DN（mm；0 表示与进口同径）
        #[serde(default)]
        outlet_dn_mm: f64,
        /// 外伸高度（mm，从容器中心轴算起）
        projection_mm: f64,
        /// 轴向偏移（mm）
        axial_offset_mm: f64,
        /// 周向方位角（度，底部排净常用 180°）
        angle_deg: f64,
        /// 公称压力（MPa）
        pn_mpa: f64,
        /// 是否带 90° 排净弯管 / 虹吸管
        #[serde(default = "default_true")]
        has_siphon_or_elbow: bool,
        /// 90° 排净弯管下垂高度 H_drop（mm；0 表示按外伸参数默认绘制）
        #[serde(default)]
        elbow_drop_height_mm: f64,
        /// 排净弯管穿裙座并配加强套管引出（裙座开孔套管）
        #[serde(default)]
        has_skirt_sleeve: bool,
        /// 轴向定位基准（父构件起点 / 封头切线）
        #[serde(default)]
        axial_datum: AxialDatum,
    },
    /// 企业非标自定义部件 / 外购件（支持长方体、圆柱/管、2D回转截面与外部 STL/OBJ 网格，正式计重进 BOM/报价/DXF/STEP）
    CustomPart {
        /// 企业图号或外购件型号（如 `STD-BOX-01`）
        #[serde(default)]
        part_no: String,
        /// 几何形态定义
        shape: CustomPartShape,
        /// 轴向偏移（mm，距父主构件起点）
        axial_offset_mm: f64,
        /// 周向方位角（度）
        angle_deg: f64,
        /// 径向偏移（mm，距壳体中心轴；<=0 时自动贴合父壳体外壁）
        #[serde(default)]
        radial_offset_mm: f64,
        /// 局部欧拉旋转角 `[rx, ry, rz]`（度）
        #[serde(default)]
        rot_deg: [f64; 3],
        /// 手填覆盖净重（kg，`None` 时按几何体积 × 密度自动计算）
        #[serde(default)]
        override_weight_kg: Option<f64>,
        /// 是否为外购件（影响 BOM 采购标记与工艺路线）
        #[serde(default)]
        is_purchased: bool,
        /// 工程备注
        #[serde(default)]
        remark: String,
    },
}
const fn default_custom_scale() -> f64 {
    1.0
}

/// 非标自定义部件几何形态
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "shape_kind")]
pub enum CustomPartShape {
    /// 长方体（仪表箱、消音器、非标支架盒等）
    Box {
        length_mm: f64,
        width_mm: f64,
        height_mm: f64,
    },
    /// 实心圆柱或空心圆管（`id_mm <= 0` 表示实心圆柱）
    Cylinder {
        od_mm: f64,
        #[serde(default)]
        id_mm: f64,
        length_mm: f64,
    },
    /// 2D 回转截面轮廓（`[r_mm, z_mm]` 点列绕局部 Z 轴旋转 360°，适合非标锻件/异径过渡段）
    RevolvedProfile { profile_rz_mm: Vec<[f64; 2]> },
    /// 外部 `.stl` / `.obj` 网格或 `.step` / `.stp` 精确几何模型（绑定父主构件坐标系并正式计重进 BOM）
    ExternalMesh {
        mesh_path: String,
        #[serde(default = "default_custom_scale")]
        scale: f64,
    },
    /// 已导入并持久化的 SolidCore B-Rep 记录及可回放特征历史。
    ImportedBrep {
        source_file: String,
        brep_record_json: String,
        #[serde(default = "default_custom_scale")]
        scale: f64,
        #[serde(default)]
        features: Vec<CustomPartFeature>,
    },
}

/// 可编辑非标件的参数化操作记录。操作按列表顺序从导入底模重放。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "feature_kind")]
pub enum CustomPartFeature {
    /// 沿局部 Z 轴放置圆柱刀具体执行布尔切除。
    CylindricalCut {
        origin_mm: [f64; 3],
        radius_mm: f64,
        height_mm: f64,
    },
}
impl CustomPartShape {
    /// 形态中文名称
    #[must_use]
    pub const fn label(&self) -> &'static str {
        match self {
            Self::Box { .. } => "长方体",
            Self::Cylinder { .. } => "圆柱/管",
            Self::RevolvedProfile { .. } => "回转截面",
            Self::ExternalMesh { .. } => "外部网格",
            Self::ImportedBrep { .. } => "可编辑 STEP 实体",
        }
    }

    /// 一行规格摘要
    #[must_use]
    pub fn spec_summary(&self) -> String {
        match self {
            Self::Box {
                length_mm,
                width_mm,
                height_mm,
            } => {
                format!("{length_mm:.0}×{width_mm:.0}×{height_mm:.0}")
            }
            Self::Cylinder {
                od_mm,
                id_mm,
                length_mm,
            } => {
                if *id_mm > 0.0 {
                    format!("Φ{od_mm:.0}/Φ{id_mm:.0}×L{length_mm:.0}")
                } else {
                    format!("Φ{od_mm:.0}×L{length_mm:.0}")
                }
            }
            Self::RevolvedProfile { profile_rz_mm } => {
                format!("回转截面({}点)", profile_rz_mm.len())
            }
            Self::ExternalMesh { mesh_path, scale } => {
                let fname = std::path::Path::new(mesh_path)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or(mesh_path);
                format!("{fname} ({scale:.1}×)")
            }
            Self::ImportedBrep {
                source_file,
                scale,
                features,
                ..
            } => {
                let fname = std::path::Path::new(source_file)
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or(source_file);
                format!("{fname} ({scale:.1}×, {} 个特征)", features.len())
            }
        }
    }

    /// 估算实体体积（m³，供无手填重量时按密度自动计重）
    #[must_use]
    pub fn estimated_volume_m3(&self) -> f64 {
        use std::f64::consts::PI;
        match self {
            Self::Box {
                length_mm,
                width_mm,
                height_mm,
            } => (length_mm.max(1.0) * width_mm.max(1.0) * height_mm.max(1.0)) * 1e-9,
            Self::Cylinder {
                od_mm,
                id_mm,
                length_mm,
            } => {
                let ro = od_mm.max(2.0) * 0.5;
                let ri = id_mm.clamp(0.0, (ro - 0.5).max(0.0));
                PI * (ro * ro - ri * ri) * length_mm.max(1.0) * 1e-9
            }
            Self::RevolvedProfile { profile_rz_mm } => {
                let mut vol_mm3 = 0.0;
                for w in profile_rz_mm.windows(2) {
                    let r0 = w[0][0].max(0.0);
                    let r1 = w[1][0].max(0.0);
                    let dz = (w[1][1] - w[0][1]).abs();
                    vol_mm3 += (PI / 3.0) * dz * (r0 * r0 + r0 * r1 + r1 * r1);
                }
                (vol_mm3 * 1e-9).max(1e-5)
            }
            Self::ExternalMesh { .. } | Self::ImportedBrep { .. } => 0.006,
        }
    }

    /// 估算外表面积（m²）
    #[must_use]
    pub fn estimated_outer_area_m2(&self) -> f64 {
        use std::f64::consts::PI;
        match self {
            Self::Box {
                length_mm,
                width_mm,
                height_mm,
            } => {
                let (l, w, h) = (length_mm.max(1.0), width_mm.max(1.0), height_mm.max(1.0));
                2.0 * (l * w + l * h + w * h) * 1e-6
            }
            Self::Cylinder {
                od_mm, length_mm, ..
            } => {
                let d = od_mm.max(2.0);
                let l = length_mm.max(1.0);
                (PI * d * l + 0.5 * PI * d * d) * 1e-6
            }
            Self::RevolvedProfile { profile_rz_mm } => {
                let mut area_mm2 = 0.0;
                for w in profile_rz_mm.windows(2) {
                    let r0 = w[0][0].max(0.0);
                    let r1 = w[1][0].max(0.0);
                    let ds = ((r1 - r0).powi(2) + (w[1][1] - w[0][1]).powi(2)).sqrt();
                    area_mm2 += PI * (r0 + r1) * ds;
                }
                (area_mm2 * 1e-6).max(0.05)
            }
            Self::ExternalMesh { .. } | Self::ImportedBrep { .. } => 0.35,
        }
    }

    /// 估算三向包络尺寸 `[dx, dy, dz]`（mm，供 2D DXF 投影轮廓使用）
    #[must_use]
    pub fn bounding_extents_mm(&self) -> [f64; 3] {
        match self {
            Self::Box {
                length_mm,
                width_mm,
                height_mm,
            } => [length_mm.max(20.0), width_mm.max(20.0), height_mm.max(20.0)],
            Self::Cylinder {
                od_mm, length_mm, ..
            } => {
                let d = od_mm.max(20.0);
                [d, d, length_mm.max(20.0)]
            }
            Self::RevolvedProfile { profile_rz_mm } => {
                let max_r = profile_rz_mm
                    .iter()
                    .map(|p| p[0].abs())
                    .fold(40.0_f64, f64::max);
                let min_z = profile_rz_mm.iter().map(|p| p[1]).fold(0.0_f64, f64::min);
                let max_z = profile_rz_mm.iter().map(|p| p[1]).fold(100.0_f64, f64::max);
                [max_r * 2.0, max_r * 2.0, (max_z - min_z).max(20.0)]
            }
            Self::ExternalMesh { .. } | Self::ImportedBrep { .. } => [240.0, 240.0, 240.0],
        }
    }

    /// 从多行文本解析 2D 回转轮廓点（每行 `r,z`，单位 mm）
    #[must_use]
    pub fn parse_revolved_profile_text(raw: &str) -> Vec<[f64; 2]> {
        let mut pts = Vec::new();
        for line in raw.lines() {
            let parts: Vec<&str> = line
                .split([',', '，', ';', '；', '\t', ' '])
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .collect();
            if parts.len() >= 2
                && let (Ok(r), Ok(z)) = (parts[0].parse::<f64>(), parts[1].parse::<f64>())
                && r.is_finite()
                && z.is_finite()
            {
                pts.push([r.max(0.0), z]);
            }
        }
        pts
    }
}

pub(crate) const fn default_true() -> bool {
    true
}

/// 吊耳安装处封头名义厚度缺省值（mm，与弹窗新建默认 16 一致，旧版文档反序列化回退值）
const fn default_lug_head_thk_mm() -> f64 {
    16.0
}

/// 支腿结构型式（NB/T 47065.2）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub enum LegType {
    /// A 型支腿（角钢）
    #[default]
    TypeA,
    /// B 型支腿（钢管）
    TypeB,
    /// C 型支腿（H 型钢）
    TypeC,
}
impl LegType {
    /// 中文名称
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::TypeA => "A 型支腿（角钢）",
            Self::TypeB => "B 型支腿（钢管）",
            Self::TypeC => "C 型支腿（H 型钢）",
        }
    }

    /// 全部选项
    pub const ALL: [Self; 3] = [Self::TypeA, Self::TypeB, Self::TypeC];
}

/// 吊耳 / 轴耳型式（HG/T 21574）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub enum LiftingLugKind {
    /// 板式侧吊耳（SP/TP）
    #[default]
    PlateSide,
    /// 轴式吊耳 / 吊轴（AX）
    TrunnionShaft,
    /// 塔顶板式吊耳
    TopPlate,
    /// 尾部翻转吊耳（TL，用于大型塔器吊装立起）
    TailLug,
}

impl LiftingLugKind {
    /// 中文名称
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::PlateSide => "板式侧吊耳",
            Self::TrunnionShaft => "轴耳(吊轴)",
            Self::TopPlate => "顶板吊耳",
            Self::TailLug => "尾吊耳(翻转)",
        }
    }

    /// 全部选项
    pub const ALL: [Self; 4] = [
        Self::PlateSide,
        Self::TrunnionShaft,
        Self::TopPlate,
        Self::TailLug,
    ];
}

/// 视镜型式（HG/T 21619~21620）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub enum SightGlassKind {
    /// 圆形带颈视镜
    #[default]
    Circular,
    /// 长圆形视镜
    Oblong,
}

impl SightGlassKind {
    /// 中文名称
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Circular => "圆形视镜",
            Self::Oblong => "长圆形视镜",
        }
    }

    /// 全部选项
    pub const ALL: [Self; 2] = [Self::Circular, Self::Oblong];
}

/// 塔内件类型
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub enum TowerInternalKind {
    /// 筛板 / 浮阀塔盘
    #[default]
    SieveTray,
    /// 规整 / 散堆填料层
    StructuredPacking,
    /// 丝网除沫器（HG/T 21618）
    MeshDemister,
}

impl TowerInternalKind {
    /// 中文名称
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::SieveTray => "塔盘",
            Self::StructuredPacking => "填料层",
            Self::MeshDemister => "丝网除沫器",
        }
    }

    /// 全部选项
    pub const ALL: [Self; 3] = [Self::SieveTray, Self::StructuredPacking, Self::MeshDemister];
}

/// 容器内部防冲 / 破涡 / 分布件型式（GB/T 151 / HG/T 20583）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub enum InternalBaffleKind {
    /// 入口防冲板（弧形/平板防冲挡板）
    #[default]
    ImpingementPlate,
    /// 出口防涡器 / 破涡十字板
    VortexBreaker,
    /// 内部多孔液体分布管
    DistributorPipe,
    /// 内部竖直中心立管与顶部分配罩（如 Φ325×8 L=1593 + Φ480×8 顶罩）
    CenterStandpipe,
    /// 内部螺旋导流曲线叶片（3 瓣 120° 均布空间螺旋面导流板）
    HelicalGuideVane,
    /// 管箱分程隔板（3200，一字/十字/多程密封分隔管程通道）
    ChannelPassPartition,
    /// 壳程纵向分程隔板（3670，沿轴向贯穿壳体对剖传热流道）
    LongitudinalBaffle,
    /// 筒体/容器溢流挡液隔板（3640，卧式堰板/切弦折流板）
    ShellOverflowBaffle,
    /// 浮头勾圈及球冠浮头封头组件（3150）
    FloatingHeadHookRing,
    /// 夹套环隙螺旋导流板（3550）
    JacketHelicalBaffle,
    /// 容器内部斜梯（3460，人孔内检修钢斜梯与踏步）
    InternalSlopeLadder,
}

impl InternalBaffleKind {
    /// 中文名称
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::ImpingementPlate => "入口防冲板",
            Self::VortexBreaker => "出口破涡器",
            Self::DistributorPipe => "液体分布管",
            Self::CenterStandpipe => "中心立管与顶罩",
            Self::HelicalGuideVane => "螺旋导流曲线叶片",
            Self::ChannelPassPartition => "管箱分程隔板",
            Self::LongitudinalBaffle => "纵向分程隔板",
            Self::ShellOverflowBaffle => "筒体挡液隔板",
            Self::FloatingHeadHookRing => "浮头勾圈组件",
            Self::JacketHelicalBaffle => "夹套螺旋导流板",
            Self::InternalSlopeLadder => "容器内部斜梯",
        }
    }

    /// 全部选项
    pub const ALL: [Self; 11] = [
        Self::ImpingementPlate,
        Self::VortexBreaker,
        Self::DistributorPipe,
        Self::CenterStandpipe,
        Self::HelicalGuideVane,
        Self::ChannelPassPartition,
        Self::LongitudinalBaffle,
        Self::ShellOverflowBaffle,
        Self::FloatingHeadHookRing,
        Self::JacketHelicalBaffle,
        Self::InternalSlopeLadder,
    ];
}

/// 解析参考底模「角度表达式」：方位角以 `*` 分隔（也接受 `,` `，` `、` 与空白），如 `160*200*240*280`。
///
/// （实体已拆至解耦模块，此处转发保持旧路径）
pub use crate::attachments_decoupled::{format_azimuth_expression, parse_azimuth_expression};

const fn default_tray_start_no() -> u32 {
    1
}

const fn default_tray_no_step() -> i32 {
    1
}

/// 第 `layer_index` 层（0 起）塔盘的图面编号：`start + index × step`，结果不小于 0
#[must_use]
pub fn tray_number(start_no: u32, step: i32, layer_index: u32) -> i64 {
    (i64::from(start_no) + i64::from(layer_index) * i64::from(step)).max(0)
}

const fn default_baffle_cut_ratio() -> f64 {
    0.25
}

const fn default_tie_rod_count() -> u32 {
    6
}

const fn default_tie_rod_dia_mm() -> f64 {
    12.0
}

/// 按 GB/T 151-2026 推导换热管有效壁厚（mm）
///
/// 当 `wall_thickness_mm > 0.0` 时采用用户指定壁厚并限制在 `[0.5, tube_od_mm * 0.4]`；
/// 当 `wall_thickness_mm <= 0.0`（如旧版 `.pvdoc` 未记录该字段）时自动回退默认壁厚：
/// Φ19 及以上常用规格默认 2.0 mm（如 Φ19×2、Φ25×2），细径管按 ~10% 外径缩放并保底 0.8 mm。
#[must_use]
pub fn effective_tube_wall_thickness_mm(tube_od_mm: f64, wall_thickness_mm: f64) -> f64 {
    let od = tube_od_mm.max(2.0);
    let max_wall = (od * 0.4).max(0.5);
    if wall_thickness_mm > 0.0 && wall_thickness_mm.is_finite() {
        wall_thickness_mm.clamp(0.5, max_wall)
    } else if od >= 19.0 {
        2.0_f64.min(max_wall)
    } else {
        (od * 0.1).clamp(0.8, 2.0).min(max_wall)
    }
}

/// 换热器管束结构形式
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub enum TubeBundleKind {
    /// 固定管板式直管管束
    #[default]
    FixedTubesheet,
    /// U 形管式可抽芯管束（含 180° 弯管段与中心分程槽道）
    UTube,
}

impl TubeBundleKind {
    /// 中文标签
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::FixedTubesheet => "固定管板管束",
            Self::UTube => "U形管管束",
        }
    }
}

/// GB/T 151 换热管布管排列形式
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub enum TubeLayoutPattern {
    /// 30° 正三角形排列（紧凑，换热面积最大）
    #[default]
    Triangular30,
    /// 60° 转角正三角形排列
    RotatedTriangular60,
    /// 90° 正方形排列（便于机械清洗管间结垢）
    Square90,
    /// 45° 转角正方形排列
    RotatedSquare45,
}

impl TubeLayoutPattern {
    /// 中文标签
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Triangular30 => "30°正三角",
            Self::RotatedTriangular60 => "60°转角三角",
            Self::Square90 => "90°正方形",
            Self::RotatedSquare45 => "45°转角正方",
        }
    }
}

impl AttachmentKind {
    /// 中文类型名称
    #[must_use]
    pub fn type_label(&self) -> &'static str {
        match self {
            Self::Nozzle {
                is_manhole: true, ..
            } => "法兰人孔",
            Self::Nozzle {
                is_manhole: false,
                pn_mpa,
                ..
            } if *pn_mpa <= 0.0 => "无焊法兰套管",
            Self::Nozzle {
                is_manhole: false, ..
            } => "接管法兰",
            Self::Saddle { .. } => "鞍座",
            Self::SupportLug { .. } => "耳座",
            Self::TubeBundle { bundle_kind, .. } => bundle_kind.label(),
            Self::SphereColumns { .. } => "球罐支柱",
            Self::StiffeningRing { .. } => "加强圈",
            Self::Platform {
                is_horizontal_vessel: true,
                ..
            } => "卧式平台",
            Self::Platform {
                is_horizontal_vessel: false,
                ..
            } => "塔器平台",
            Self::Ladder {
                is_spiral: true, ..
            } => "螺旋盘梯",
            Self::Ladder {
                is_spiral: false, ..
            } => "直梯",
            Self::PreWeldClip { .. } => "预焊件组",
            Self::SupportLeg { leg_type, .. } => leg_type.label(),
            Self::LiftingLug { lug_kind, .. } => lug_kind.label(),
            Self::SightGlass { glass_kind, .. } => glass_kind.label(),
            Self::TowerInternal { internal_kind, .. } => internal_kind.label(),
            Self::NameplateAndGround { .. } => "铭牌座/接地极",
            Self::NameplateBracket { .. } => "铭牌支架",
            Self::GroundLug { .. } => "静电接地板",
            Self::LevelGauge {
                is_magnetic: true, ..
            } => "磁翻板液位计",
            Self::LevelGauge {
                is_magnetic: false, ..
            } => "玻璃板液位计",
            Self::Handhole {
                is_quick_open: true,
                ..
            } => "快开手孔",
            Self::Handhole {
                is_quick_open: false,
                ..
            } => "法兰手孔",
            Self::InsulationSupportRing { .. } => "保温支承圈",
            Self::HelicalStrake { .. } => "螺旋破风板",
            Self::InternalBaffleOrPipe { baffle_kind, .. } => baffle_kind.label(),
            Self::BracketSupport { .. } => "支承式支座",
            Self::SafetyReliefDevice { device_kind, .. } => device_kind.label(),
            Self::ExternalJacketOrCoil { jacket_kind, .. } => jacket_kind.label(),
            Self::AgitatorAssembly { .. } => "顶置搅拌器",
            Self::BreatherAndArrestor {
                has_flame_arrestor: true,
                ..
            } => "呼吸阀+阻火器",
            Self::BreatherAndArrestor {
                has_flame_arrestor: false,
                ..
            } => "呼吸阀",
            Self::CathodicAnode { .. } => "牺牲阳极块组",
            Self::DrainAndVentSet {
                has_siphon_or_elbow: true,
                ..
            } => "排净弯管口",
            Self::DrainAndVentSet {
                has_siphon_or_elbow: false,
                ..
            } => "排净/放空口",
            Self::CustomPart {
                is_purchased: true, ..
            } => "外购自定义件",
            Self::CustomPart {
                is_purchased: false,
                ..
            } => "自定义非标件",
        }
    }

    /// 管口/人孔法兰子件统一类型名：用户可见层用「管口」/「人孔」，「接管」仅保留在制造语境。
    ///
    /// kernel 生成 RenderPart、GUI 子件树与 BOM 分类必须共用此方法，避免同物多名。
    #[must_use]
    pub const fn nozzle_flange_label(&self) -> &'static str {
        match self {
            Self::Nozzle {
                is_manhole: true, ..
            } => "人孔法兰",
            _ => "管口法兰",
        }
    }

    /// 规格描述
    #[must_use]
    pub fn spec_description(&self) -> String {
        match self {
            Self::Nozzle {
                dn_mm,
                pn_mpa,
                angle_deg,
                flange_spec,
                ..
            } => {
                let mut base = if *pn_mpa <= 0.0 && !flange_spec.is_class_series() {
                    format!("DN{dn_mm:.0} 无焊法兰 @{angle_deg:.0}°")
                } else if flange_spec.is_class_series() {
                    let cl = flange_spec.class_rating.unwrap_or(150);
                    format!(
                        "DN{dn_mm:.0} CL{cl} {} {} @{angle_deg:.0}°",
                        flange_spec.flange_type, flange_spec.facing
                    )
                } else {
                    format!(
                        "DN{dn_mm:.0} PN{pn_mpa:.1} {} {} @{angle_deg:.0}°",
                        flange_spec.flange_type, flange_spec.facing
                    )
                };
                if !flange_spec.pipe_series.trim().is_empty() {
                    base.push_str(&format!(" {}系列", flange_spec.pipe_series.trim()));
                }
                if !flange_spec.pipe_schedule.trim().is_empty() {
                    base.push_str(&format!(" {}", flange_spec.pipe_schedule.trim()));
                }
                if !flange_spec.flange_material.trim().is_empty() {
                    base.push_str(&format!(" [法兰:{}]", flange_spec.flange_material.trim()));
                }
                if flange_spec.repad_od_mm > 0.5 || flange_spec.repad_thickness_mm > 0.5 {
                    base.push_str(&format!(
                        " 补强圈D2={:.0}×{:.0}",
                        flange_spec.repad_od_mm, flange_spec.repad_thickness_mm
                    ));
                }
                if flange_spec.internal_projection_mm > 1.0 {
                    base.push_str(&format!(
                        " 内伸L2={:.0}",
                        flange_spec.internal_projection_mm
                    ));
                }
                if flange_spec.eccentricity_mm.abs() > 1.0 {
                    base.push_str(&format!(" 偏心E={:.0}", flange_spec.eccentricity_mm));
                }
                if flange_spec.has_blind_flange {
                    base.push_str(" +BL");
                }
                if flange_spec.has_elbow {
                    base.push_str(" +90°弯头");
                    if !flange_spec.elbow_material.trim().is_empty() {
                        base.push_str(&format!("({})", flange_spec.elbow_material.trim()));
                    }
                }
                base
            }
            Self::Saddle {
                center_height_mm,
                wrap_angle_deg,
                spec,
                ..
            } => {
                let st = if spec.saddle_type.trim().is_empty() {
                    "BI"
                } else {
                    spec.saddle_type.trim()
                };
                let end = if spec.is_sliding { "S" } else { "F" };
                let tr = if spec.is_transport_saddle {
                    " [运输鞍座]"
                } else {
                    ""
                };
                format!(
                    "NB/T 47065.1-2018 {st}-{end} H={center_height_mm:.0} {wrap_angle_deg:.0}°{tr}"
                )
            }
            Self::SupportLug {
                count,
                slotted_hole,
                ..
            } => format!(
                "耳座 ×{count} ({})",
                if *slotted_hole {
                    "长圆孔防热胀"
                } else {
                    "标准圆孔"
                }
            ),
            Self::TubeBundle {
                bundle_kind,
                layout_pattern,
                tube_od_mm,
                tube_wall_thickness_mm,
                pitch_mm,
                length_mm,
                baffle_count,
                tie_rod_count,
                ..
            } => {
                let wt = effective_tube_wall_thickness_mm(*tube_od_mm, *tube_wall_thickness_mm);
                format!(
                    "{}({}) Φ{tube_od_mm:.0}×{wt:.1}×L{length_mm:.0} P={pitch_mm:.0} {baffle_count}折流板 {tie_rod_count}拉杆",
                    bundle_kind.label(),
                    layout_pattern.label()
                )
            }
            Self::SphereColumns {
                count,
                column_od_mm,
                ..
            } => format!("赤道支柱 Φ{column_od_mm:.0} ×{count}"),
            Self::StiffeningRing {
                height_mm,
                thickness_mm,
                section,
                ..
            } => {
                let model = if section.section_model.trim().is_empty() {
                    format!("-{height_mm:.0}×{thickness_mm:.0}")
                } else {
                    section.section_model.trim().to_string()
                };
                let side = if section.on_inside { "内" } else { "外" };
                format!("加强圈 {model} ({side})")
            }
            Self::Platform {
                elevation_mm,
                sweep_angle_deg,
                width_mm,
                ..
            } => format!(
                "HG/T 21543-2009 EL+{elevation_mm:.0} 宽{width_mm:.0} {sweep_angle_deg:.0}°"
            ),
            Self::Ladder {
                start_elevation_mm,
                end_elevation_mm,
                is_spiral,
                has_safety_cage,
                ..
            } => format!(
                "{} EL{start_elevation_mm:.0}~{end_elevation_mm:.0}{}",
                if *is_spiral { "盘梯" } else { "直梯" },
                if *has_safety_cage { "(带护笼)" } else { "" }
            ),
            Self::PreWeldClip {
                count,
                latitude_deg,
                clip_width_mm,
                clip_height_mm,
                azimuths_deg,
            } => {
                if azimuths_deg.is_empty() {
                    format!(
                        "预焊件 {clip_width_mm:.0}×{clip_height_mm:.0} ×{count} @{latitude_deg:+.0}°"
                    )
                } else {
                    format!(
                        "预焊件 {clip_width_mm:.0}×{clip_height_mm:.0} ×{count} @{latitude_deg:+.0}° 方位 {}",
                        format_azimuth_expression(azimuths_deg)
                    )
                }
            }
            Self::SupportLeg {
                leg_type,
                count,
                leg_height_mm,
                section_size_mm,
                ..
            } => format!(
                "{} ×{count} 规格{section_size_mm:.0} H={leg_height_mm:.0}",
                leg_type.label()
            ),
            Self::LiftingLug {
                lug_kind,
                count,
                rated_load_ton,
                ..
            } => format!("{} ×{count} Q={rated_load_ton:.1}t", lug_kind.label()),
            Self::SightGlass {
                glass_kind,
                dn_mm,
                slot_length_mm,
                pn_mpa,
                angle_deg,
                glass_material,
                ..
            } => {
                let glass_tag = if glass_material.trim().is_empty() {
                    String::new()
                } else {
                    format!(" {}", glass_material.trim())
                };
                if *glass_kind == SightGlassKind::Oblong && *slot_length_mm > 0.0 {
                    format!(
                        "长圆视镜 DN{dn_mm:.0}×L{slot_length_mm:.0} PN{pn_mpa:.1} @{angle_deg:.0}°{glass_tag}"
                    )
                } else {
                    format!("圆形视镜 DN{dn_mm:.0} PN{pn_mpa:.1} @{angle_deg:.0}°{glass_tag}")
                }
            }
            Self::TowerInternal {
                internal_kind,
                layer_count,
                tray_spacing_mm,
                layer_thickness_mm,
                diameter_mm,
                support_ring_width_mm,
                support_ring_thickness_mm,
                downcomer_thickness_mm,
                packing_material,
                packing_bulk_density_kg_m3,
                ..
            } => {
                let mut base = format!(
                    "{} Φ{diameter_mm:.0} ×{layer_count}层 间距{tray_spacing_mm:.0} 厚{layer_thickness_mm:.0}",
                    internal_kind.label()
                );
                if *support_ring_width_mm > 0.0 && *support_ring_thickness_mm > 0.0 {
                    base.push_str(&format!(
                        " 支撑圈{support_ring_width_mm:.0}×{support_ring_thickness_mm:.0}"
                    ));
                }
                if *internal_kind == TowerInternalKind::SieveTray && *downcomer_thickness_mm > 0.0 {
                    base.push_str(&format!(" 降液板G={downcomer_thickness_mm:.1}"));
                }
                if *internal_kind == TowerInternalKind::StructuredPacking
                    && !packing_material.trim().is_empty()
                {
                    base.push_str(&format!(" 填料:{}", packing_material.trim()));
                }
                if *internal_kind == TowerInternalKind::StructuredPacking
                    && *packing_bulk_density_kg_m3 > 0.0
                {
                    base.push_str(&format!(" 堆密度{packing_bulk_density_kg_m3:.0}kg/m³"));
                }
                base
            }
            Self::NameplateAndGround {
                insulation_thickness_mm,
                has_ground_lug,
                angle_deg,
                ..
            } => format!(
                "TSG 21 铭牌座(保温{insulation_thickness_mm:.0}mm){} @{angle_deg:.0}°",
                if *has_ground_lug { "+接地极" } else { "" }
            ),
            Self::NameplateBracket {
                plate_width_mm,
                plate_height_mm,
                standoff_mm,
                insulation_thickness_mm,
                angle_deg,
                ..
            } => format!(
                "铭牌支架 {plate_width_mm:.0}×{plate_height_mm:.0} 外伸{} @{angle_deg:.0}°",
                if *standoff_mm > 0.0 {
                    format!("{standoff_mm:.0}")
                } else {
                    format!(
                        "自动{:.0}",
                        nameplate_standoff_from_insulation(*insulation_thickness_mm)
                    )
                }
            ),
            Self::GroundLug {
                count,
                effective_length_mm,
                plate_width_mm,
                plate_thickness_mm,
                bolt_spec,
                angle_deg,
                ..
            } => format!(
                "静电接地板 {count}处 {effective_length_mm:.0}×{plate_width_mm:.0}×δ{plate_thickness_mm:.0} {bolt_spec} @{angle_deg:.0}°"
            ),
            Self::LevelGauge {
                dn_mm,
                center_distance_mm,
                pn_mpa,
                angle_deg,
                is_magnetic,
                has_drain_valve,
                has_heat_tracing,
                has_remote_transmitter,
                ..
            } => {
                let mut opts = String::new();
                if *has_drain_valve {
                    opts.push_str("+排污阀");
                }
                if *has_heat_tracing {
                    opts.push_str("+伴热");
                }
                if *has_remote_transmitter {
                    opts.push_str("+远传");
                }
                format!(
                    "{} DN{dn_mm:.0} L={center_distance_mm:.0} PN{pn_mpa:.1} @{angle_deg:.0}°{opts}",
                    if *is_magnetic {
                        "磁翻板液位计"
                    } else {
                        "玻璃板液位计"
                    }
                )
            }
            Self::Handhole {
                dn_mm,
                pn_mpa,
                angle_deg,
                is_quick_open,
                ..
            } => format!(
                "{} DN{dn_mm:.0} PN{pn_mpa:.1} @{angle_deg:.0}°",
                if *is_quick_open {
                    "回转盖快开手孔"
                } else {
                    "法兰手孔"
                }
            ),
            Self::InsulationSupportRing {
                ring_count,
                ring_spacing_mm,
                ring_width_mm,
                ring_thickness_mm,
                ..
            } => format!(
                "保温支承圈 {ring_width_mm:.0}×{ring_thickness_mm:.0} ×{ring_count}圈 间距{ring_spacing_mm:.0}"
            ),
            Self::HelicalStrake {
                height_mm,
                pitch_mm,
                starts,
                width_mm,
                thickness_mm,
                ..
            } => format!(
                "{starts}头螺旋破风板 {width_mm:.0}×{thickness_mm:.0} H={height_mm:.0} 螺距{pitch_mm:.0}"
            ),
            Self::InternalBaffleOrPipe {
                baffle_kind,
                size_mm,
                thickness_mm,
                angle_deg,
                ..
            } => format!(
                "{} 规格{size_mm:.0}×{thickness_mm:.0} @{angle_deg:.0}°",
                baffle_kind.label()
            ),
            Self::BracketSupport {
                count,
                support_height_mm,
                base_width_mm,
                has_repad,
                ..
            } => format!(
                "NB/T 47065.4 支承式支座 ×{count} H={support_height_mm:.0} 宽{base_width_mm:.0}{}",
                if *has_repad { "(带垫板)" } else { "" }
            ),
            Self::SafetyReliefDevice {
                device_kind,
                dn_mm,
                outlet_dn_mm,
                set_pressure_mpa,
                angle_deg,
                ..
            } => {
                let outlet_tag = if *outlet_dn_mm > 0.0 {
                    format!("/DN{outlet_dn_mm:.0}")
                } else {
                    String::new()
                };
                format!(
                    "{} DN{dn_mm:.0}{outlet_tag} Pset={set_pressure_mpa:.2}MPa @{angle_deg:.0}°",
                    device_kind.label()
                )
            }
            Self::ExternalJacketOrCoil {
                jacket_kind,
                jacket_length_mm,
                gap_or_pipe_dn_mm,
                wall_thickness_mm,
                ..
            } => format!(
                "{} L={jacket_length_mm:.0} 规格{gap_or_pipe_dn_mm:.0}×{wall_thickness_mm:.0}",
                jacket_kind.label()
            ),
            Self::AgitatorAssembly {
                shaft_diameter_mm,
                shaft_length_mm,
                impeller_diameter_mm,
                impeller_stages,
                motor_power_kw,
                ..
            } => format!(
                "搅拌器 {motor_power_kw:.1}kW 轴Φ{shaft_diameter_mm:.0}×L{shaft_length_mm:.0} 桨Φ{impeller_diameter_mm:.0}×{impeller_stages}层"
            ),
            Self::BreatherAndArrestor {
                dn_mm,
                outlet_dn_mm,
                has_flame_arrestor,
                angle_deg,
                ..
            } => {
                let outlet_tag = if *outlet_dn_mm > 0.0 {
                    format!("/DN{outlet_dn_mm:.0}")
                } else {
                    String::new()
                };
                format!(
                    "{} DN{dn_mm:.0}{outlet_tag} @{angle_deg:.0}°",
                    if *has_flame_arrestor {
                        "呼吸阀+阻火器"
                    } else {
                        "呼吸阀"
                    }
                )
            }
            Self::CathodicAnode {
                count,
                anode_length_mm,
                unit_weight_kg,
                ..
            } => format!("牺牲阳极块 L={anode_length_mm:.0} ×{count}块 ({unit_weight_kg:.1}kg/块)"),
            Self::DrainAndVentSet {
                dn_mm,
                outlet_dn_mm,
                pn_mpa,
                angle_deg,
                has_siphon_or_elbow,
                elbow_drop_height_mm,
                has_skirt_sleeve,
                ..
            } => {
                let mut extras = String::new();
                if *outlet_dn_mm > 0.0 {
                    extras.push_str(&format!("/DN{outlet_dn_mm:.0}"));
                }
                if *has_siphon_or_elbow && *elbow_drop_height_mm > 0.0 {
                    extras.push_str(&format!(" 下垂{elbow_drop_height_mm:.0}"));
                }
                if *has_skirt_sleeve {
                    extras.push_str(" 穿裙套管");
                }
                format!(
                    "{} DN{dn_mm:.0}{extras} PN{pn_mpa:.1} @{angle_deg:.0}°",
                    if *has_siphon_or_elbow {
                        "排净弯管/虹吸口"
                    } else {
                        "排净/放空口"
                    }
                )
            }
            Self::CustomPart {
                part_no,
                shape,
                angle_deg,
                is_purchased,
                ..
            } => {
                let tag = if part_no.trim().is_empty() {
                    "非标"
                } else {
                    part_no.trim()
                };
                let src = if *is_purchased { "外购" } else { "自制" };
                format!(
                    "{tag}({src}) {} {} @{angle_deg:.0}°",
                    shape.label(),
                    shape.spec_summary()
                )
            }
        }
    }

    /// 当父主构件内径从 `old_di` 变更为 `new_di` 时，同步补偿附属件外伸高度、鞍座中心高与内件直径
    #[must_use]
    pub fn with_parent_diameter_change(&self, old_di: f64, new_di: f64) -> Option<Self> {
        let diff = new_di - old_di;
        let delta_r = diff * 0.5;
        if delta_r.abs() < 1e-3 || new_di <= 0.0 {
            return None;
        }
        let mut cloned = self.clone();
        let min_proj = new_di * 0.5 + 100.0;
        let updated = match &mut cloned {
            Self::Nozzle { projection_mm, .. }
            | Self::SightGlass { projection_mm, .. }
            | Self::LevelGauge { projection_mm, .. }
            | Self::Handhole { projection_mm, .. }
            | Self::SafetyReliefDevice { projection_mm, .. }
            | Self::BreatherAndArrestor { projection_mm, .. }
            | Self::DrainAndVentSet { projection_mm, .. } => {
                *projection_mm = (*projection_mm + delta_r).max(min_proj);
                true
            }
            Self::Saddle {
                center_height_mm, ..
            } => {
                *center_height_mm = (*center_height_mm + delta_r).max(new_di * 0.5 + 150.0);
                true
            }
            Self::TowerInternal { diameter_mm, .. } => {
                *diameter_mm = (*diameter_mm + diff).max(200.0);
                true
            }
            Self::TubeBundle {
                outer_limit_dia_mm, ..
            } => {
                *outer_limit_dia_mm = (*outer_limit_dia_mm + diff).max(150.0);
                true
            }
            Self::CustomPart {
                radial_offset_mm, ..
            } if *radial_offset_mm > 0.0 => {
                *radial_offset_mm = (*radial_offset_mm + delta_r).max(min_proj);
                true
            }
            _ => false,
        };
        if updated { Some(cloned) } else { None }
    }
}

/// Return the unique, ascending landing levels inside a straight ladder's span.
#[must_use]
pub fn ladder_landing_levels(start: f64, end: f64, levels: &[f64]) -> Vec<f64> {
    let mut valid = levels
        .iter()
        .copied()
        .filter(|level| level.is_finite() && *level > start && *level < end)
        .collect::<Vec<_>>();
    valid.sort_by(f64::total_cmp);
    valid.dedup();
    valid
}

#[cfg(test)]
mod tests {
    use super::*;

    /// P2 旧文档兼容测试：缺少本次新增字段的旧版 JSON 仍可无损反序列化且默认回退合理
    #[test]
    fn p2_new_attachment_fields_deserialize_from_legacy_json() -> Result<(), String> {
        let legacy_cases = [
            // 1. 视镜（缺 glass_material / flange_material）
            r#"{"SightGlass":{"glass_kind":"Circular","dn_mm":100.0,"slot_length_mm":0.0,"projection_mm":750.0,"axial_offset_mm":500.0,"angle_deg":90.0,"pn_mpa":1.6}}"#,
            // 2. 塔内件（缺支撑圈/降液板/填料材质与堆密度）
            r#"{"TowerInternal":{"internal_kind":"StructuredPacking","axial_start_mm":600.0,"layer_count":2,"tray_spacing_mm":1200.0,"layer_thickness_mm":1000.0,"diameter_mm":1400.0}}"#,
            // 3. 液位计（缺排污阀/伴热/远传）
            r#"{"LevelGauge":{"dn_mm":25.0,"center_distance_mm":800.0,"projection_mm":820.0,"axial_offset_mm":400.0,"angle_deg":90.0,"pn_mpa":1.6}}"#,
            // 4. 安全泄放装置（缺 outlet_dn_mm / axial_datum）
            r#"{"SafetyReliefDevice":{"device_kind":"SafetyValve","dn_mm":50.0,"set_pressure_mpa":1.6,"projection_mm":800.0,"axial_offset_mm":300.0,"angle_deg":0.0}}"#,
            // 5. 呼吸阀/阻火器（缺 outlet_dn_mm / axial_datum）
            r#"{"BreatherAndArrestor":{"dn_mm":150.0,"projection_mm":850.0,"axial_offset_mm":400.0,"angle_deg":0.0}}"#,
            // 6. 排净/放空组件（缺 outlet_dn_mm / elbow_drop_height_mm / has_skirt_sleeve / axial_datum）
            r#"{"DrainAndVentSet":{"dn_mm":40.0,"projection_mm":800.0,"axial_offset_mm":200.0,"angle_deg":180.0,"pn_mpa":1.6}}"#,
        ];
        for raw in legacy_cases {
            let kind: AttachmentKind =
                serde_json::from_str(raw).map_err(|e| format!("旧版 JSON 反序列化失败: {e}"))?;
            match &kind {
                AttachmentKind::SightGlass {
                    glass_material,
                    flange_material,
                    ..
                } => {
                    assert!(glass_material.is_empty());
                    assert!(flange_material.is_empty());
                }
                AttachmentKind::TowerInternal {
                    support_ring_width_mm,
                    support_ring_thickness_mm,
                    downcomer_thickness_mm,
                    packing_material,
                    packing_bulk_density_kg_m3,
                    ..
                } => {
                    assert!(support_ring_width_mm.abs() < 1e-9);
                    assert!(support_ring_thickness_mm.abs() < 1e-9);
                    assert!(downcomer_thickness_mm.abs() < 1e-9);
                    assert!(packing_material.is_empty());
                    assert!(packing_bulk_density_kg_m3.abs() < 1e-9);
                }
                AttachmentKind::LevelGauge {
                    has_drain_valve,
                    has_heat_tracing,
                    has_remote_transmitter,
                    ..
                } => {
                    assert!(!has_drain_valve);
                    assert!(!has_heat_tracing);
                    assert!(!has_remote_transmitter);
                }
                AttachmentKind::SafetyReliefDevice {
                    outlet_dn_mm,
                    axial_datum,
                    ..
                }
                | AttachmentKind::BreatherAndArrestor {
                    outlet_dn_mm,
                    axial_datum,
                    ..
                } => {
                    assert!(outlet_dn_mm.abs() < 1e-9);
                    assert_eq!(*axial_datum, AxialDatum::ComponentStart);
                }
                AttachmentKind::DrainAndVentSet {
                    outlet_dn_mm,
                    elbow_drop_height_mm,
                    has_skirt_sleeve,
                    axial_datum,
                    ..
                } => {
                    assert!(outlet_dn_mm.abs() < 1e-9);
                    assert!(elbow_drop_height_mm.abs() < 1e-9);
                    assert!(!has_skirt_sleeve);
                    assert_eq!(*axial_datum, AxialDatum::ComponentStart);
                }
                other => return Err(format!("意外的附属件变体: {other:?}")),
            }
            // 新字段写入后再次往返不丢失
            let serialized = serde_json::to_string(&kind).map_err(|e| e.to_string())?;
            let roundtrip: AttachmentKind =
                serde_json::from_str(&serialized).map_err(|e| e.to_string())?;
            assert_eq!(roundtrip, kind);
        }
        Ok(())
    }
}
