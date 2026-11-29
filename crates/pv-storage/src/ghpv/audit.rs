//! GHPV 导入有损点只读审计（R1：零静默替换）

use super::*;
use pv_model::ProjectMeta;

/// 审计字段：转换器按 `keys` 取值，未命中即落默认值 `default`（镜像 `convert_*` 的键表）
struct AuditField {
    field: &'static str,
    keys: &'static [&'static str],
    numeric: bool,
    default: &'static str,
}

impl AuditField {
    const fn num(
        field: &'static str,
        keys: &'static [&'static str],
        default: &'static str,
    ) -> Self {
        Self {
            field,
            keys,
            numeric: true,
            default,
        }
    }

    const fn text(
        field: &'static str,
        keys: &'static [&'static str],
        default: &'static str,
    ) -> Self {
        Self {
            field,
            keys,
            numeric: false,
            default,
        }
    }

    /// 在属性表 / contrast 中按与转换器相同的取值函数探测命中
    fn hit(
        &self,
        props: &HashMap<String, GhpvProperty>,
        contrast: Option<&HashMap<String, String>>,
    ) -> bool {
        if self.numeric {
            extract_f64_any(props, contrast, self.keys, &[]).is_some()
        } else {
            extract_str_any(props, contrast, self.keys, &[]).is_some()
        }
    }
}

/// 对一组字段逐一审计：未命中的记 `FieldDefaulted`
fn audit_fields(
    report: &mut GhpvImportReport,
    node_path: &str,
    props: &HashMap<String, GhpvProperty>,
    contrast: Option<&HashMap<String, String>>,
    fields: &[AuditField],
) {
    for f in fields {
        if !f.hit(props, contrast) {
            push_warning(
                report,
                GhpvImportWarningKind::FieldDefaulted,
                node_path,
                format!(
                    "{} 落默认值 {}（{} 未命中）",
                    f.field,
                    f.default,
                    f.keys.join("/")
                ),
            );
        }
    }
}

/// 只读审计：遍历原始 GHPV 树，产出导入有损告警与统计（不修改树、不依赖转换结果）
pub(super) fn audit_ghpv_root(
    root_json: &GhpvDocumentRoot,
    default_title: &str,
    brep_bytes_dropped: u64,
) -> GhpvImportReport {
    let mut report = GhpvImportReport::default();
    let Some(root_node) = root_json.root.as_ref() else {
        return report;
    };

    // 体量：B-Rep / 零部件明细 / 节点级 contrast
    let (total_nodes, detail_dropped, contrast_pairs) = count_ghpv_tree(root_node);
    report.stats.source_node_count = total_nodes;
    report.stats.detail_node_count_dropped = detail_dropped;
    report.stats.node_contrast_pairs_dropped = contrast_pairs;
    if let Some(g) = root_json.geometry.as_ref() {
        report.stats.brep_shape_count_dropped =
            u64::try_from(g.shape_count.unwrap_or(0)).unwrap_or(0);
    }
    report.stats.brep_bytes_dropped = brep_bytes_dropped;
    let brep_shapes = report.stats.brep_shape_count_dropped;
    if brep_shapes > 0 || brep_bytes_dropped > 0 {
        push_warning(
            &mut report,
            GhpvImportWarningKind::GeometryDropped,
            "",
            format!(
                "B-Rep 几何 {brep_shapes} 个形状 / {brep_bytes_dropped} 字节与视口预览不读取，仅转换 document.json 参数"
            ),
        );
    }
    if detail_dropped > 0 {
        push_warning(
            &mut report,
            GhpvImportWarningKind::NodesDropped,
            "",
            format!(
                "丢弃零部件明细节点 {detail_dropped} 个（kind=4/5/6：螺栓/螺母/垫圈/折流板/拉杆等），节点级 contrast 键值对 {contrast_pairs} 个随之不保留"
            ),
        );
    }

    // 根参数：类型化键之外的根 contrast 仅以字符串进 extra_params
    let root_contrast = root_node.contrast.as_ref();
    report.stats.root_contrast_keys_untyped = root_contrast.map_or(0, |c| {
        c.iter()
            .filter(|(k, v)| {
                !ROOT_CONTRAST_TYPED_KEYS.contains(&k.as_str()) && !v.trim().is_empty()
            })
            .count()
    });

    // 元数据：仅当未提供 DesignPressureA 时才由设备法兰 PN 推断；位号取文件名而非 itemno
    let explicit_design_pressure_a = root_contrast
        .and_then(|c| c.get("DesignPressureA"))
        .and_then(|s| parse_first_f64_str(s));
    let has_explicit_design_p_a = explicit_design_pressure_a.is_some();
    let design_pressure_a =
        explicit_design_pressure_a.unwrap_or_else(|| ProjectMeta::default().design_pressure_a_mpa);
    if let Some(itemno) = root_contrast
        .and_then(|c| c.get("itemno"))
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        && itemno != default_title
    {
        push_warning(
            &mut report,
            GhpvImportWarningKind::MetadataOverwritten,
            "",
            format!(
                "设备位号取文件名「{default_title}」而非 itemno「{itemno}」；itemno 已保留于 extra_params GHPV.itemno，导出时优先写回"
            ),
        );
    }

    // 装配点 → 构件链 → 主构件 / 附件
    let empty_props = HashMap::new();
    let root_children = root_node.children.as_deref().unwrap_or_default();
    let skipped_roots = root_children
        .iter()
        .filter(|n| !(n.part_type == Some(1000) && n.kind == Some(0)))
        .count();
    if skipped_roots > 0 {
        push_warning(
            &mut report,
            GhpvImportWarningKind::NodesDropped,
            "",
            format!("根下 {skipped_roots} 个非 (1000,0) 装配点子节点整体丢弃"),
        );
    }
    for ap_node in root_children
        .iter()
        .filter(|n| n.part_type == Some(1000) && n.kind == Some(0))
    {
        let ap_name = ap_node.name.as_deref().unwrap_or("装配点");
        for chain in ap_node.children.as_deref().unwrap_or_default() {
            let chain_path = format!("{ap_name}/{}", chain.name.as_deref().unwrap_or(""));
            let chain_children = chain.children.as_deref().unwrap_or_default();
            let Some(main_sub) = chain_children.iter().find(|n| n.kind == Some(2)) else {
                push_warning(
                    &mut report,
                    GhpvImportWarningKind::NodesDropped,
                    &chain_path,
                    "构件链无 kind=2 主构件，整链（含附件）丢弃".to_string(),
                );
                continue;
            };
            let main_props = main_sub.additional_data.as_ref().unwrap_or(&empty_props);
            audit_main_node(
                &mut report,
                &chain_path,
                main_sub,
                main_props,
                chain_children,
                design_pressure_a,
                has_explicit_design_p_a,
            );
            for att in chain_children.iter().filter(|n| n.kind == Some(3)) {
                let is_parent_head = matches!(main_sub.part_type, Some(1020 | 1130 | 1190 | 1280))
                    || (main_sub.part_type == Some(1030)
                        && !main_sub.name.as_deref().unwrap_or("").contains("球壳"));
                audit_attachment_node(&mut report, &chain_path, att, is_parent_head);
            }
        }
    }
    report
}

/// 审计主构件节点（kind=2）：未识别类型 / 字段默认值 / 假定常数 / 设计压力覆盖
fn audit_main_node(
    report: &mut GhpvImportReport,
    node_path: &str,
    node: &GhpvNode,
    props: &HashMap<String, GhpvProperty>,
    chain_children: &[GhpvNode],
    design_pressure_a: f64,
    has_explicit_design_p_a: bool,
) {
    report.stats.main_component_count += 1;
    let part_type = node.part_type.unwrap_or(1000);
    let contrast = node.contrast.as_ref();
    let name = node.name.as_deref().unwrap_or("");
    let part_key = node.part_key.as_deref().unwrap_or("");
    if !KNOWN_MAIN_PART_TYPES.contains(&part_type) {
        report.stats.unknown_main_count += 1;
        push_warning(
            report,
            GhpvImportWarningKind::UnknownPartType,
            node_path,
            format!(
                "主构件「{name}」partType={part_type} partKey={part_key} 未映射，保留占位筒体 Ø1000×14×500 并在构件名加后缀"
            ),
        );
        return;
    }
    let constants = |report: &mut GhpvImportReport, detail: &str| {
        push_warning(
            report,
            GhpvImportWarningKind::ConstantAssumed,
            node_path,
            detail.to_string(),
        );
    };
    let sub_nodes = node.children.as_deref().unwrap_or_default();
    match part_type {
        1070 | 1060 => audit_fields(
            report,
            node_path,
            props,
            contrast,
            &[
                AuditField::num(
                    "筒体内径",
                    &["f_shelldiameter", "inner_dia", "shell_diameter", "Di", "ID"],
                    "1000",
                ),
                AuditField::num(
                    "筒体壁厚",
                    &["g_shellthickness", "thk", "shell_thk", "thickness"],
                    "16",
                ),
                AuditField::num(
                    "筒体长度",
                    &["h_shelllength", "shell_length", "length", "L"],
                    "1000",
                ),
            ],
        ),
        1170 => {
            audit_fields(
                report,
                node_path,
                props,
                contrast,
                &[
                    AuditField::num("罐底内径", TANK_BOTTOM_DIAMETER_KEYS, "3000"),
                    AuditField::num("罐底中幅板厚", TANK_BOTTOM_PLATE_KEYS, "8"),
                    AuditField::num("罐底环板厚", TANK_BOTTOM_ANNULAR_KEYS, "中幅板厚+2.0"),
                ],
            );
            constants(report, "罐底坡度固定 0.015（数据无对应键）");
        }
        1180 => audit_fields(
            report,
            node_path,
            props,
            contrast,
            &[
                AuditField::num("罐壁内径", TANK_SHELL_DIAMETER_KEYS, "3000"),
                AuditField::num("罐壁厚度", TANK_SHELL_THICKNESS_KEYS, "10"),
                AuditField::num("罐壁高度", TANK_SHELL_HEIGHT_KEYS, "4000"),
            ],
        ),
        1190 => {
            audit_fields(
                report,
                node_path,
                props,
                contrast,
                &[
                    AuditField::num("罐顶内径", TANK_ROOF_DIAMETER_KEYS, "3000"),
                    AuditField::text("罐顶型式", TANK_ROOF_TYPE_KEYS, "Dome"),
                ],
            );
            constants(
                report,
                "罐顶厚度默认 6.0、拱高默认 0.15D（TankRoof_Dome_t1/t2/h 语义未定，未映射）",
            );
        }
        1080 => {
            audit_fields(
                report,
                node_path,
                props,
                contrast,
                &[
                    AuditField::num("裙座内径", &["g_ID", "ID", "skirt_id"], "1600"),
                    AuditField::num("裙座高度", &["i_SkirtH", "skirt_h", "height"], "3000"),
                    AuditField::num("裙座厚度", &["j_SkirtTHK", "skirt_thk", "thickness"], "12"),
                    AuditField::text(
                        "地脚螺栓规格",
                        &["m_boltSize", "skirt_anchorboltsize", "bolt_size"],
                        "M36",
                    ),
                    AuditField::text("搭接下封头", &["overlap_bottom_head"], "true"),
                    AuditField::num(
                        "基础环外径",
                        &[
                            "q_basePlateOD",
                            "skirt_baseod",
                            "base_ring_od_mm",
                            "base_ring_od",
                        ],
                        "底径+260",
                    ),
                    AuditField::num(
                        "基础环厚度",
                        &["r_basePlateTHK", "skirt_detb", "base_ring_thickness_mm"],
                        "24",
                    ),
                    AuditField::num(
                        "地脚螺栓数量",
                        &[
                            "n_boltNumber",
                            "skirt_anchorboltquantity",
                            "anchor_bolt_count",
                            "bolt_count",
                        ],
                        "16",
                    ),
                    AuditField::num(
                        "地脚螺栓分布圆",
                        &[
                            "o_BCD",
                            "skirt_basebcd",
                            "anchor_bolt_circle_mm",
                            "bolt_circle",
                        ],
                        "底径+160",
                    ),
                    AuditField::text("螺栓座型式", SKIRT_CHAIR_TYPE_KEYS, "圈座"),
                ],
            );
            if extract_str_any(
                props,
                contrast,
                &[
                    "s_ribbedePlateH",
                    "skirt_l1",
                    "t_ribbedePlateTHK",
                    "skirt_detg",
                    "u_coverPlateTHK",
                    "skirt_detc",
                    "v_padPlateTHK",
                    "skirt_detz",
                ],
                &[],
            )
            .is_none()
            {
                constants(
                    report,
                    "裙座螺栓座其余尺寸（筋板/盖板/垫板厚度等）取 SkirtChairSpec 默认值",
                );
            }
        }
        1130 => audit_fields(
            report,
            node_path,
            props,
            contrast,
            &[
                AuditField::num("平盖厚度", FLAT_COVER_THICKNESS_KEYS, "40"),
                AuditField::num("平盖外径", FLAT_COVER_DIAMETER_KEYS, "1000"),
            ],
        ),
        1010 => audit_fields(
            report,
            node_path,
            props,
            contrast,
            &[
                AuditField::num(
                    "锥壳小端内径",
                    &["i_cone_d_", "cone_d_", "d1", "cone_d1"],
                    "500",
                ),
                AuditField::num(
                    "锥壳大端内径",
                    &["j_cone_D", "cone_D", "d2", "cone_d2"],
                    "1000",
                ),
                AuditField::num(
                    "锥壳厚度",
                    &["k_cone_t", "cone_t", "thk", "thickness"],
                    "16",
                ),
                AuditField::num(
                    "锥壳总长",
                    &["l_cone_H", "cone_H", "cone_h", "length"],
                    "800",
                ),
            ],
        ),
        1040 => {
            audit_fields(
                report,
                node_path,
                props,
                contrast,
                &[
                    AuditField::num(
                        "设备法兰内径",
                        &[
                            "p_Bdflid",
                            "bdflid",
                            "inner_dia",
                            "k_Bdflstddn",
                            "bdflstddn",
                        ],
                        "600",
                    ),
                    AuditField::num(
                        "设备法兰外径",
                        &["q_Bdflod", "bdflod", "outer_dia", "od"],
                        "900",
                    ),
                    AuditField::num(
                        "设备法兰总高",
                        &["s_TotalHeight", "bdflwh", "o_Bdflthk", "bdflthk", "thk"],
                        "120",
                    ),
                    AuditField::num("设备法兰 PN", EQUIPMENT_FLANGE_PN_KEYS, "2.5"),
                    AuditField::text(
                        "设备法兰密封面",
                        &["n_Bdflfacetype", "bdflfacetype", "facing"],
                        "RF",
                    ),
                    AuditField::num("设备法兰螺栓数", EQUIPMENT_FLANGE_BOLT_COUNT_KEYS, "24"),
                ],
            );
            if let Some(raw_pn) = extract_f64_any(
                props,
                contrast,
                EQUIPMENT_FLANGE_PN_KEYS,
                &["公称压力", "法兰压力等级"],
            ) {
                let (pn_mpa, note) = equipment_flange_pressure_to_mpa(raw_pn);
                if let Some(note) = note {
                    constants(
                        report,
                        &format!("设备法兰 PN {raw_pn} → {pn_mpa:.3} MPa：{note}"),
                    );
                }
                if !has_explicit_design_p_a && pn_mpa > design_pressure_a {
                    push_warning(
                        report,
                        GhpvImportWarningKind::MetadataOverwritten,
                        node_path,
                        format!(
                            "未提供 DesignPressureA，设计压力 A {design_pressure_a:.3} MPa 将由「{name}」法兰 PN {pn_mpa:.3} MPa 推断"
                        ),
                    );
                }
            }
        }
        1050 => {
            audit_fields(
                report,
                node_path,
                props,
                contrast,
                &[AuditField::num(
                    "垫片公称直径",
                    &["gbfl_msg_gakd1", "h_GasketDN", "gasket_DN", "dn"],
                    "600",
                )],
            );
            if extract_f64_any(props, contrast, &["gbfl_msg_gakd2", "gasket_od"], &[]).is_none()
                || extract_f64_any(props, contrast, &["gbfl_msg_gakthk1", "gasket_thk"], &[])
                    .is_none()
            {
                constants(
                    report,
                    "垫片外径或厚度未命中真实键（gbfl_msg_gakd2/gakthk1），局部按常数回退",
                );
            }
        }
        1090 | 1100 | 1120 => {
            let sub_od = sub_nodes.iter().find_map(|sub| {
                sub.additional_data
                    .as_ref()
                    .and_then(|p| extract_f64(p, "k_"))
            });
            let sub_thk = sub_nodes.iter().find_map(|sub| {
                sub.additional_data
                    .as_ref()
                    .and_then(|p| extract_f64(p, "j_"))
            });
            for (field, own_keys, sub_val, default) in [
                ("管板外径", &["k_", "od"][..], sub_od, "1200"),
                ("管板厚度", &["j_", "uc_", "thk"][..], sub_thk, "80"),
            ] {
                if extract_f64_any(props, contrast, own_keys, &[]).is_none() && sub_val.is_none() {
                    push_warning(
                        report,
                        GhpvImportWarningKind::FieldDefaulted,
                        node_path,
                        format!(
                            "{field} 落默认值 {default}（{} 及首个子节点 k_/j_ 未命中）",
                            own_keys.join("/")
                        ),
                    );
                }
            }
            let layout = chain_children
                .iter()
                .find(|n| n.kind == Some(3) && n.part_type == Some(3140));
            let empty_props = HashMap::new();
            let layout_props = layout
                .and_then(|l| l.additional_data.as_ref())
                .unwrap_or(&empty_props);
            let layout_contrast = layout.and_then(|l| l.contrast.as_ref());
            let tube_child_props = layout
                .and_then(|l| l.children.as_deref())
                .and_then(|c| c.iter().find(|s| s.name.as_deref() == Some("换热管")))
                .and_then(|s| s.additional_data.as_ref());
            let tube_od_hit =
                tube_child_props.is_some_and(|p| {
                    extract_f64_any(p, None, &["f_TubeOd", "od", "tube_od"], &[]).is_some()
                }) || extract_f64_any(layout_props, layout_contrast, TUBE_LAYOUT_OD_KEYS, &[])
                    .is_some()
                    || extract_f64_any(props, contrast, &["tube_od"], &[]).is_some();
            let tube_pitch_hit = tube_child_props
                .is_some_and(|p| extract_f64_any(p, None, &["pitch", "tube_pitch"], &[]).is_some())
                || extract_f64_any(layout_props, layout_contrast, TUBE_LAYOUT_PITCH_KEYS, &[])
                    .is_some()
                || extract_f64_any(props, contrast, &["tube_pitch"], &[]).is_some();
            let own_holes = extract_f64_any(props, contrast, TUBESHEET_HOLE_COUNT_KEYS, &[])
                .filter(|v| *v > 0.0);
            let layout_tubes = extract_f64_any(
                layout_props,
                layout_contrast,
                TUBE_LAYOUT_TUBE_COUNT_KEYS,
                &[],
            )
            .is_some();
            let holes_hit = own_holes.is_some()
                || layout_tubes
                || extract_f64_any(props, contrast, &["hole_count"], &[]).is_some();
            for (field, hit, default) in [
                ("管板换热管外径", tube_od_hit, "19.05"),
                ("管板管心距", tube_pitch_hit, "25"),
                ("管板孔数", holes_hit, "680"),
            ] {
                if !hit {
                    push_warning(
                        report,
                        GhpvImportWarningKind::FieldDefaulted,
                        node_path,
                        format!(
                            "{field} 落默认值 {default}（管板自身及同链管排 tube_od/tube_pitch/tube_holes_number/f_tubeNumber 未命中）"
                        ),
                    );
                }
            }
        }
        1020 | 1030 => {
            audit_fields(
                report,
                node_path,
                props,
                contrast,
                &[
                    AuditField::num(
                        "封头内径",
                        &[
                            "head_diameter",
                            "f_HeadDia",
                            "head_dia",
                            "f_shelldiameter",
                            "inner_dia",
                            "Di",
                        ],
                        "1000",
                    ),
                    AuditField::num(
                        "封头名义厚度",
                        &[
                            "head_nominal_thk",
                            "thk",
                            "g_shellthickness",
                            "head_min_thk",
                            "headthkBFforming",
                        ],
                        "16",
                    ),
                    AuditField::num(
                        "封头直边高度",
                        &["ellipskirtlen", "straight_h", "skirt_len"],
                        "25(Di≤2000)/40",
                    ),
                    AuditField::text(
                        "封头标准",
                        &["ellipstandard", "stand", "standard"],
                        "GB/T 25198-2023",
                    ),
                ],
            );
            if part_type == 1030
                && extract_str_any(props, contrast, &["pv_kind"], &["构件类型"]).is_none()
            {
                constants(
                    report,
                    "球形封头(partType 1030) 无 pv_kind 标记，按椭圆封头映射",
                );
            }
            if extract_str_any(props, contrast, &["pv_kind"], &["构件类型"]).as_deref()
                != Some("SphericalDishedHead")
                && extract_f64_any(props, contrast, &["headthkBFforming"], &[]).is_none()
            {
                constants(
                    report,
                    "封头投料厚度 = 名义厚度 + 2.0（headthkBFforming 未命中）",
                );
            }
            if extract_str_any(props, contrast, &["pv_kind"], &["构件类型"]).as_deref()
                != Some("SphericalDishedHead")
                && extract_f64_any(props, contrast, &["head_min_thk"], &[]).is_none()
            {
                constants(
                    report,
                    "封头最小成型厚度 = 名义厚度 × 0.85（head_min_thk 未命中）",
                );
            }
        }
        1110 => {
            audit_fields(
                report,
                node_path,
                props,
                contrast,
                &[
                    AuditField::num(
                        "膨胀节公称直径",
                        &["expan_dns", "k_expan_do", "expan_do"],
                        "1000",
                    ),
                    AuditField::num("膨胀节壁厚", &["expan_s", "l_expan_s", "thk"], "10"),
                    AuditField::num(
                        "膨胀节总长",
                        &["expan_total_length", "o_expan_total_length", "length"],
                        "320",
                    ),
                    AuditField::num("膨胀节波数", &["expan_nb", "h_expan_nb"], "2"),
                    AuditField::num("膨胀节波高", &["expan_h", "i_expan_h"], "80"),
                    AuditField::num("膨胀节波距", &["expan_p", "n_expan_p"], "120"),
                    AuditField::text(
                        "膨胀节标准",
                        &["expan_standard", "p_expan_standard"],
                        "GB/T 16749-2018",
                    ),
                ],
            );
            constants(report, "膨胀节层数固定 1");
        }
        1210 => audit_fields(
            report,
            node_path,
            props,
            contrast,
            &[
                AuditField::num("夹套筒体内径", &["h_dj", "f_ds", "InnerShellDsi"], "1200"),
                AuditField::num("夹套筒体壁厚", &["i_tj", "g_ts", "InnerShellts"], "10"),
                AuditField::num("夹套筒体长度", &["ia_Hj", "length"], "2000"),
            ],
        ),
        1280 => {
            audit_fields(
                report,
                node_path,
                props,
                contrast,
                &[
                    AuditField::num("夹套封头直径", &["Jkehab_dj", "Jkehab_di"], "1200"),
                    AuditField::num(
                        "夹套封头名义厚度",
                        &["Jkehab_detn", "Jkehab_deti", "headthkBFforming"],
                        "10",
                    ),
                    AuditField::num("夹套封头直边高度", &["Jkehab_hj", "Jkehab_hi"], "25"),
                    AuditField::text("夹套封头标准", &["ellipstandard"], "GB/T 25198-2023"),
                ],
            );
            if extract_f64_any(props, contrast, &["Jkehab_minthk"], &[]).is_none() {
                constants(
                    report,
                    "夹套封头最小成型厚度 = 名义厚度 × 0.85（Jkehab_minthk 未命中）",
                );
            }
        }
        1260 => audit_fields(
            report,
            node_path,
            props,
            contrast,
            &[
                AuditField::num("三通内径", &["id1", "Tees_d0", "DN", "Tees_dn"], "100"),
                AuditField::num("三通壁厚", &["thk1", "Tees_t0"], "6"),
                AuditField::num("三通长度", &["length1", "Tees_c1"], "150"),
            ],
        ),
        1270 => audit_fields(
            report,
            node_path,
            props,
            contrast,
            &[
                AuditField::num("虚拟筒体内径", &["vshell_id"], "300"),
                AuditField::num("虚拟筒体壁厚", &["vshell_thk"], "10"),
                AuditField::num("虚拟筒体长度", &["vshell_length"], "200"),
            ],
        ),
        _ => {}
    }
}

/// 审计附件节点（kind=3）：未识别类型 / 字段默认值 / 假定常数
fn audit_attachment_node(
    report: &mut GhpvImportReport,
    chain_path: &str,
    node: &GhpvNode,
    is_parent_head: bool,
) {
    report.stats.attachment_count += 1;
    let part_type = node.part_type.unwrap_or(3030);
    let empty = HashMap::new();
    let props = node.additional_data.as_ref().unwrap_or(&empty);
    let contrast = node.contrast.as_ref();
    let name = node.name.as_deref().unwrap_or("");
    let node_path = format!("{chain_path}/{name}");
    let part_key = node.part_key.as_deref().unwrap_or("");
    if META_ATTACHMENT_PART_TYPES.contains(&part_type) {
        return;
    }
    if !KNOWN_ATTACHMENT_PART_TYPES.contains(&part_type) {
        report.stats.unknown_attachment_count += 1;
        push_warning(
            report,
            GhpvImportWarningKind::UnknownPartType,
            &node_path,
            format!(
                "附件 partType={part_type} partKey={part_key} 未映射，保留占位 DN50 PN2.5 接管并在构件名加后缀"
            ),
        );
        return;
    }
    let constants = |report: &mut GhpvImportReport, detail: &str| {
        push_warning(
            report,
            GhpvImportWarningKind::ConstantAssumed,
            &node_path,
            detail.to_string(),
        );
    };
    let sub_nodes = node.children.as_deref().unwrap_or_default();
    match part_type {
        3030 => {
            let raw_pn = extract_f64_any(
                props,
                contrast,
                &["sso_pn", "pn", "att_gbfl_pn"],
                &["公称压力", "压力等级", "PN"],
            );
            audit_fields(
                report,
                &node_path,
                props,
                contrast,
                &[
                    AuditField::num("接管 DN", &["sso_dns", "dn", "att_gbfl_dn"], "50"),
                    AuditField::num("接管方位角", &["att_gbfl_alf", "alf", "angle"], "0"),
                    AuditField::num(
                        "接管外伸 L1",
                        &[
                            "center_projection_mm",
                            "att_gbfl_outl",
                            "L1",
                            "outl",
                            "projection",
                        ],
                        "250",
                    ),
                    AuditField::text(
                        "法兰标准",
                        NOZZLE_FLANGE_STANDARD_KEYS,
                        "HG/T 20592-2009(NozzleFlangeSpec 默认)",
                    ),
                    AuditField::text("法兰材料", NOZZLE_FLANGE_MATERIAL_KEYS, "空(沿用接管材质)"),
                    AuditField::num("偏心距 E", NOZZLE_ECCENTRICITY_KEYS, "0"),
                    AuditField::text("配对法兰盖", NOZZLE_BLIND_FLANGE_KEYS, "false"),
                    AuditField::text("弯头", NOZZLE_ELBOW_KEYS, "false"),
                ],
            );
            let is_head_nozzle = is_parent_head
                || extract_str_any(props, contrast, &["rgNozzleFlangePosition"], &[])
                    .is_some_and(|v| v == "1");
            if extract_nozzle_axial_offset(props, contrast, is_head_nozzle).is_none() {
                push_warning(
                    report,
                    GhpvImportWarningKind::FieldDefaulted,
                    &node_path,
                    "接管轴向定位 落默认值 按序号推断（att_gbfl_startl/startl/axial_loc 未命中）"
                        .to_string(),
                );
            }
            if extract_f64_any(
                props,
                contrast,
                NOZZLE_INTERNAL_PROJECTION_KEYS,
                &["内伸长度L2", "内伸长度"],
            )
            .is_none()
            {
                push_warning(
                    report,
                    GhpvImportWarningKind::FieldDefaulted,
                    &node_path,
                    "内伸长度 L2 落默认值 0（att_gbfl_inl/att_gbfl_l2 未命中）".to_string(),
                );
            }
            if raw_pn.is_none() {
                push_warning(
                    report,
                    GhpvImportWarningKind::FieldDefaulted,
                    &node_path,
                    "接管 PN 落默认值 1.6（sso_pn/pn/att_gbfl_pn 未命中）".to_string(),
                );
            } else if let Some(raw) = raw_pn {
                let (mpa, note) = nozzle_pressure_to_mpa(raw);
                if let Some(note) = note {
                    constants(report, &format!("接管 PN {raw} → {mpa:.3} MPa：{note}"));
                }
            }
            let type_face = extract_flange_type_and_face(props, contrast).is_some();
            // 补强圈材料：仅当节点带补强圈（att_gbfl_reintp≠0 或 att_gbfl_padod 非空）而材料键缺失时才告警
            let has_repad = extract_str_any(props, contrast, &["att_gbfl_reintp"], &[])
                .is_some_and(|v| v != "0")
                || extract_str_any(props, contrast, &["att_gbfl_padod"], &[]).is_some();
            if has_repad
                && !AuditField::text("补强圈材料", NOZZLE_REPAD_MATERIAL_KEYS, "空")
                    .hit(props, contrast)
            {
                push_warning(
                    report,
                    GhpvImportWarningKind::FieldDefaulted,
                    &node_path,
                    "补强圈材料 落默认值 空（ReinforcingPad_mt/att_gbfl_rmat 未命中）".to_string(),
                );
            }
            let type_hit =
                AuditField::text("法兰型式", NOZZLE_FLANGE_TYPE_KEYS, "WN").hit(props, contrast);
            let face_hit =
                AuditField::text("密封面", NOZZLE_FLANGE_FACING_KEYS, "RF").hit(props, contrast);
            if !(type_face || type_hit) {
                push_warning(
                    report,
                    GhpvImportWarningKind::FieldDefaulted,
                    &node_path,
                    "法兰型式 落默认值 WN（att_gbfl_tpandface / att_gbfl_type 未命中）".to_string(),
                );
            }
            if !(type_face || face_hit) {
                push_warning(
                    report,
                    GhpvImportWarningKind::FieldDefaulted,
                    &node_path,
                    "密封面 落默认值 RF（att_gbfl_tpandface / att_gbfl_face 未命中）".to_string(),
                );
            }
            let pipe_thk_hit =
                sub_nodes.iter().any(|sub| {
                    sub.additional_data.as_ref().is_some_and(|p| {
                        extract_f64_by_label_or_key(p, "g_PipeThickness", "接管壁厚")
                            .or_else(|| extract_f64(p, "thk"))
                            .is_some()
                    })
                }) || AuditField::num("接管壁厚", &["abt", "thk", "wall_thk", "pipe_thk"], "6")
                    .hit(props, contrast);
            if !pipe_thk_hit {
                push_warning(
                    report,
                    GhpvImportWarningKind::FieldDefaulted,
                    &node_path,
                    "接管壁厚 落默认值 6（子节点 g_PipeThickness 及 abt/thk 未命中）".to_string(),
                );
            }
            // Class 等级：旧键命中或 PN 原值≥100（Class 磅级规则）即为有值；PN 系列为 None 属预期，不告警
            let class_hit =
                AuditField::text("Class 等级", NOZZLE_CLASS_KEYS, "None").hit(props, contrast);
            if let Some(raw) = raw_pn.filter(|p| *p >= 100.0)
                && !class_hit
            {
                constants(
                    report,
                    &format!(
                        "Class 等级 {} 取自 sso_pn 原值（≥100 视为 Class 磅级的规则）",
                        raw.round()
                    ),
                );
            }
        }
        3050 => {
            audit_fields(
                report,
                &node_path,
                props,
                contrast,
                &[
                    AuditField::num(
                        "鞍座底板宽度",
                        &["j_BaseplateWidth", "az_b1", "width"],
                        "220",
                    ),
                    AuditField::num("鞍座包角", &["az_coverang", "wrap_angle"], "120"),
                    AuditField::num(
                        "鞍座定位",
                        &["p_SaddleLoc", "az_loc", "saddle_loc"],
                        "按母壳长度 20%/80% 推断",
                    ),
                    AuditField::text(
                        "鞍座型式",
                        &["g_Specification", "saddle_type"],
                        "SaddleDetailSpec 默认",
                    ),
                ],
            );
            if extract_f64_any(
                props,
                contrast,
                &["center_h", "center_height_mm", "az_h"],
                &["鞍座中心高", "中心高"],
            )
            .is_none()
            {
                constants(
                    report,
                    "鞍座中心高按母壳外半径+200（无母壳半径时 1100）推断",
                );
            }
        }
        3140 => {
            let tube_props = sub_nodes
                .iter()
                .find(|s| s.name.as_deref() == Some("换热管"))
                .and_then(|s| s.additional_data.as_ref());
            let tube_od_hit = tube_props.is_some_and(|p| {
                extract_f64_any(p, None, &["f_TubeOd", "od", "tube_od"], &[]).is_some()
            }) || AuditField::num("换热管外径", TUBE_LAYOUT_OD_KEYS, "19.05")
                .hit(props, contrast);
            let length_hit = tube_props.is_some_and(|p| {
                extract_f64_any(p, None, &["h_TubeLength", "length", "tube_len"], &[]).is_some()
            });
            let pitch_hit = tube_props
                .is_some_and(|p| extract_f64_any(p, None, &["pitch", "tube_pitch"], &[]).is_some())
                || AuditField::num("管心距", TUBE_LAYOUT_PITCH_KEYS, "25").hit(props, contrast);
            let baffle_hit = tube_props
                .is_some_and(|p| extract_f64_any(p, None, &["baffle_count"], &[]).is_some())
                || AuditField::num(
                    "折流板数",
                    &["BaffleA_number", "BaffleB_number", "BaffleC_number"],
                    "10",
                )
                .hit(props, contrast);
            let limit_hit = tube_props
                .is_some_and(|p| extract_f64_any(p, None, &["outer_limit_dia_mm"], &[]).is_some())
                || AuditField::num("布管限定圆", TUBE_LAYOUT_LIMIT_KEYS, "1000")
                    .hit(props, contrast);
            for (field, hit, default) in [
                ("换热管外径", tube_od_hit, "19.05"),
                ("换热管长度", length_hit, "4877"),
                ("管心距", pitch_hit, "25"),
                ("折流板数", baffle_hit, "10"),
                ("布管限定圆", limit_hit, "1000"),
                (
                    "拉杆数量",
                    AuditField::text("拉杆数量", TUBE_LAYOUT_TIE_ROD_COUNT_KEYS, "12")
                        .hit(props, contrast),
                    "12",
                ),
                (
                    "拉杆直径",
                    AuditField::num("拉杆直径", TUBE_LAYOUT_TIE_ROD_DIA_KEYS, "12")
                        .hit(props, contrast),
                    "12",
                ),
                (
                    "管束排列",
                    AuditField::text("管束排列", TUBE_LAYOUT_PATTERN_KEYS, "正三角形30°")
                        .hit(props, contrast),
                    "正三角形30°",
                ),
                (
                    "管束型式",
                    AuditField::text("管束型式", TUBE_LAYOUT_TYPE_KEYS, "固定管板")
                        .hit(props, contrast),
                    "固定管板",
                ),
            ] {
                if !hit {
                    push_warning(
                        report,
                        GhpvImportWarningKind::FieldDefaulted,
                        &node_path,
                        format!("{field} 落默认值 {default}（管排 contrast 真实键未命中）"),
                    );
                }
            }
            constants(report, "折流板切口 0.25、分程数 0 为常数");
        }
        3010 => {
            audit_fields(
                report,
                &node_path,
                props,
                contrast,
                &[
                    AuditField::num(
                        "支腿高度",
                        &["leg_H0", "l_leg_H0", "leg_h", "height"],
                        "1000",
                    ),
                    AuditField::num("支腿数量", &["leg_num", "leg_count", "count"], "4"),
                    AuditField::num(
                        "支腿型材规格",
                        &["leg_aq", "leg_ax", "leg_bb", "section_size"],
                        "114",
                    ),
                    AuditField::num("支腿轴向位置", &["leg_toweldline", "axial_offset"], "200"),
                    AuditField::num(
                        "支腿起始角度",
                        &["leg_startangle", "ga_StartAngle", "start_angle"],
                        "45",
                    ),
                ],
            );
            let has_type =
                extract_str_any(props, contrast, &["LegType", "leg_type"], &[]).is_some();
            let has_pad =
                extract_str_any(props, contrast, &["leg_withPad", "has_repad"], &["带垫板"])
                    .is_some();
            if !(has_type && has_pad) {
                constants(report, "支腿型式或垫板未命中真实键，按名称/默认值回退");
            }
        }
        3020 => {
            audit_fields(
                report,
                &node_path,
                props,
                contrast,
                &[
                    AuditField::num(
                        "耳座定位",
                        &["ear_lug_position", "gb_EarPosition", "axial_loc"],
                        "800",
                    ),
                    AuditField::num("耳座数量", &["ear_lug_count", "lug_count", "count"], "4"),
                    AuditField::num(
                        "耳座起始角度",
                        &["ear_lug_start_angle", "ga_StartAngle", "start_angle"],
                        "45",
                    ),
                ],
            );
            constants(report, "耳座默认无长圆孔");
        }
        3060 | 3110 | 3340 | 3350 => {
            audit_fields(
                report,
                &node_path,
                props,
                contrast,
                &[AuditField::num(
                    "吊耳额定吊重",
                    &[
                        "i_LiftingWeight",
                        "sp_LiftingLoad",
                        "lp_ratedWeight",
                        "tl_ratedWeight",
                        "load_ton",
                    ],
                    "10",
                )],
            );
            let has_direct_loc = extract_f64_any(
                props,
                contrast,
                &[
                    "ax_loc",
                    "lp_startl",
                    "tl_startl",
                    "sp_startl",
                    "axial_offset",
                ],
                &["轴向位置", "安装位置"],
            )
            .is_some();
            let has_shh_loc = extract_f64_any(props, contrast, &["sp_h"], &[]).is_some()
                && extract_f64_any(props, contrast, &["sp_shh"], &[]).is_some();
            let has_loc = has_direct_loc || has_shh_loc;
            let has_ang = extract_f64_any(
                props,
                contrast,
                &[
                    "ax_alf",
                    "lp_angle2",
                    "tl_angle",
                    "sp_start_angle",
                    "start_angle",
                ],
                &["起始角度", "角度"],
            )
            .is_some();
            let has_proj = extract_f64_any(
                props,
                contrast,
                &["ax_l", "sp_l2", "lp_L", "tl_L", "projection_mm"],
                &["外伸长度"],
            )
            .is_some();
            if !(has_loc && has_ang && has_proj) {
                constants(report, "吊耳定位/角度/外伸或数量局部按默认值回退");
            }
        }
        3070 => {
            audit_fields(
                report,
                &node_path,
                props,
                contrast,
                &[AuditField::text(
                    "加强圈规格",
                    &["g_size", "sr_size", "sr_DB", "size"],
                    "120×12",
                )],
            );
            if extract_str_any(props, contrast, &["sr_E", "axial_offset"], &["轴向位置"])
                .and_then(|s| parse_first_f64_str(&s))
                .is_none()
            {
                constants(report, "加强圈轴向位置固定 500");
            }
        }
        3160 => {
            audit_fields(
                report,
                &node_path,
                props,
                contrast,
                &[
                    AuditField::num("支座高度", &["l_bs_h", "la_bs_h", "support_h"], "350"),
                    AuditField::num("支座起始角度", &["m_bs_startangle", "start_angle"], "30"),
                ],
            );
            constants(report, "支座数量 4、底板宽 200、轴向 250、垫板 true 为常数");
        }
        3190 => {
            let has_any =
                extract_f64_any(props, contrast, &["np_loc", "axial_offset"], &["轴向位置"])
                    .is_some()
                    || extract_f64_any(
                        props,
                        contrast,
                        &["np_angle", "angle"],
                        &["方位角", "角度"],
                    )
                    .is_some()
                    || extract_f64_any(
                        props,
                        contrast,
                        &["np_H", "ea_tt", "insulation_thk"],
                        &["保温厚度"],
                    )
                    .is_some();
            if !has_any {
                constants(report, "铭牌轴向 1200、角度 0、保温 60、接地 true 为常数");
            }
        }
        3240 | 3270 => {
            audit_fields(
                report,
                &node_path,
                props,
                contrast,
                &[
                    AuditField::num("梯子起始标高", &["g_startHeight", "start_h"], "0"),
                    AuditField::num("梯子结束标高", &["h_endHeight", "end_h"], "4000"),
                    AuditField::num("梯宽", &["ld_W", "width"], "500"),
                ],
            );
            let has_ang = if part_type == 3270 {
                extract_f64_any(props, contrast, &["ec_Yp", "ld_Yp"], &[]).is_some()
            } else {
                extract_f64_any(
                    props,
                    contrast,
                    &["ed_angle", "ld_angle", "angle"],
                    &["起始角度", "角度"],
                )
                .is_some()
            };
            let has_cage =
                extract_str_any(props, contrast, &["ld_isHavePCH", "has_safety_cage"], &[])
                    .is_some();
            if !(has_ang && has_cage) {
                constants(report, "梯子角度或安全笼未命中真实键，按高差/默认值推断");
            }
        }
        3250 | 3260 | 3520 => {
            let is_horizontal_vessel = part_type == 3520;
            let mut fields = vec![AuditField::num(
                "平台标高",
                &[
                    "g_startHeight",
                    "f_Distance",
                    "HCP_H",
                    "hc_height",
                    "hd_EL",
                    "platform_h",
                ],
                if is_horizontal_vessel { "700" } else { "3000" },
            )];
            if !is_horizontal_vessel {
                fields.push(AuditField::num(
                    "平台起始角度",
                    &["ed_angle", "j_angle", "start_angle"],
                    "0",
                ));
                fields.push(AuditField::num(
                    "平台结束角度",
                    &["eda_endAngle", "end_angle"],
                    "起始+135",
                ));
            }
            let width_hit = (is_horizontal_vessel
                && extract_str_any(props, contrast, &["HCP_platformInformation"], &[])
                    .and_then(|s| parse_hcp_platform_width(&s))
                    .is_some())
                || AuditField::num(
                    "平台宽度",
                    &["i_W", "g_W1", "HCP_dpLength", "width"],
                    "1000",
                )
                .hit(props, contrast);
            audit_fields(report, &node_path, props, contrast, &fields);
            if !width_hit {
                push_warning(
                    report,
                    GhpvImportWarningKind::FieldDefaulted,
                    &node_path,
                    "平台宽度 落默认值 1000（HCP_platformInformation/i_W/g_W1 未命中）".to_string(),
                );
            }
            if extract_f64_any(
                props,
                contrast,
                &["ld_hrHeight", "guardrail_h"],
                &["护栏高度"],
            )
            .is_none()
            {
                constants(report, "平台护栏高度固定 1050");
            }
        }
        3310 | 3510 => audit_fields(
            report,
            &node_path,
            props,
            contrast,
            &[
                AuditField::num("托架轴向定位", &["HCPS_X1", "h_lc"], "1000"),
                AuditField::num("托架宽度", &["HCPS_W", "j_W"], "300"),
                AuditField::num("托架高度", &["i_H", "HCPS_Length2"], "400"),
            ],
        ),
        3320 => {
            let has_real =
                extract_str_any(props, contrast, &["n_h", "insu_h1", "axial_start"], &[])
                    .and_then(|s| parse_first_f64_str(&s))
                    .is_some()
                    || extract_f64_any(
                        props,
                        contrast,
                        &["insu_count", "ring_count", "i_w", "insu_detsi", "ia_t1"],
                        &[],
                    )
                    .is_some();
            if !has_real {
                constants(report, "保温支承圈起始 1000/3 圈/间距 2500/60×6 为常数");
            }
        }
        3390 => {
            let has_real = extract_f64_any(
                props,
                contrast,
                &[
                    "ine",
                    "oute",
                    "pipeD",
                    "coil_D",
                    "pipet",
                    "abt",
                    "pipeDistance",
                ],
                &["入口定位", "出口定位"],
            )
            .is_some();
            if !has_real {
                constants(
                    report,
                    "盘管半管/起始 300/长 1800/DN80/厚 5/螺距 140 为常数",
                );
            }
        }
        _ => {}
    }
}
