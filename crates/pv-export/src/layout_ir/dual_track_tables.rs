//! 双轨 2D 单一矢量 IR 表格与 `LayoutRequest` 构建器（自 `dual_track.rs` 拆出）
//!
//! 为 A 轨工程图（总装 / 基础提资）与 B 轨 6 大工序生成结构化 `LayoutRequest`，
//! 全部表格默认开启 `allow_pagination = true`，由 `plan_document_layout` 确定性防越界排版。

use crate::layout_ir::dual_track::{
    DualTrackBuildOptions, DualTrackSheetKind, ResolvedModelSnapshot,
};
use crate::layout_ir::paper::{
    LayoutRequest, SizeMM, TableColumn, TableFlow, TableInput, TableStyle,
};

/// 按轨道/工序构造确定性 `LayoutRequest`（全部长表开启自动续表分页，严禁静默出框）
#[must_use]
pub(crate) fn build_layout_request(
    snap: &ResolvedModelSnapshot,
    kind: DualTrackSheetKind,
    options: &DualTrackBuildOptions,
) -> LayoutRequest {
    let base = LayoutRequest {
        track: kind.track(),
        paper: options.paper,
        orientation: options.orientation,
        title_block_size: SizeMM::new(180.0, 56.0),
        main_views_min: SizeMM::new(220.0, 175.0),
        table_flow: TableFlow::TopDown,
        table_style: TableStyle {
            header_font_height_mm: 3.2,
            cell_font_height_mm: 3.0,
            cell_padding_x_mm: 1.4,
            cell_padding_y_mm: 1.0,
        },
        ..LayoutRequest::default()
    };

    match kind {
        DualTrackSheetKind::AssemblyGeneral => LayoutRequest {
            design_data_table: Some(build_design_data_table(snap)),
            nozzle_table: Some(build_nozzle_table(snap)),
            bom_table: Some(build_bom_table(snap)),
            tech_notes: build_engineering_tech_notes(snap),
            ..base
        },
        DualTrackSheetKind::FoundationPlan => LayoutRequest {
            design_data_table: Some(build_foundation_load_table(snap)),
            nozzle_table: Some(build_foundation_anchor_table(snap)),
            tech_notes: vec![
                "1. 本基础提资图由单一三维解析快照自动生成，地脚螺栓孔尺寸严格对齐标准支座记录。".to_string(),
                "2. 卧式双鞍座固定端(F)为圆孔、滑动端(S)为轴向长圆孔，支座反力按实际质心力矩平衡计算。".to_string(),
                "3. 土建施工前须复核地脚螺栓预埋标高、中心距偏差 ±2 mm 与混凝土二次灌浆层厚度。".to_string(),
            ],
            ..base
        },
        DualTrackSheetKind::Shop01PlateUnfold => LayoutRequest {
            bom_table: Some(build_shop01_unfold_table(snap)),
            tech_notes: vec![
                "1. 下料尺寸 = 理论展开值 + 切割/卷圆工艺余量；筒节按中径 π(Di+δ) 展开。".to_string(),
                "2. 封头压制毛坯须核对最小成形厚度与直边高度，热成形后按炉批做试板复验。".to_string(),
            ],
            ..base
        },
        DualTrackSheetKind::Shop02NozzleSaddle => LayoutRequest {
            bom_table: Some(build_shop02_nozzle_table(snap)),
            tech_notes: vec![
                "1. 接管净长 Lnet 已扣除壳体内壁交线 si 与配对法兰总高 H，加计内伸长度 L2。".to_string(),
                "2. 马鞍相贯鱼嘴按壳体母材外径与接管外径解析放样，补强圈配 M10 信号检漏孔。".to_string(),
            ],
            ..base
        },
        DualTrackSheetKind::Shop03WeldNdt => LayoutRequest {
            bom_table: Some(build_shop03_weld_table(snap)),
            tech_notes: vec![
                "1. 焊缝统一按 A/B/C/D 四类编号，与总装工程图及无损检测委托单 100% 绑定。".to_string(),
                "2. 相邻筒节 A 类纵缝错开弧长须满足 ≥ 3δ 且 ≥ 100 mm；邻近开孔区段执行 100% RT。".to_string(),
            ],
            ..base
        },
        DualTrackSheetKind::Shop04FitupLayout => LayoutRequest {
            bom_table: Some(build_shop04_fitup_table(snap)),
            tech_notes: vec![
                "1. 统一零方位 0° 为主基准母线，顺时针展平量取弧长 S；轴向标高 EL 由设备基准切线起算。".to_string(),
                "2. 组对前在壳体外壁冲眼标记 0°/90°/180°/270° 四条主基准线及环缝基准。".to_string(),
            ],
            ..base
        },
        DualTrackSheetKind::Shop05MachiningSupport => LayoutRequest {
            bom_table: Some(build_shop05_machining_table(snap)),
            tech_notes: vec![
                "1. 换热器管板全孔坐标与折流板裁孔均直接消费 L2 唯一布管求解快照，零截断、零规格冲突。".to_string(),
                "2. 鞍座固定端(F)与滑动端(S)独立单件出图，底板与孔槽尺寸与基础提资图同源一致。".to_string(),
            ],
            ..base
        },
        DualTrackSheetKind::Shop06LiningUnfold => LayoutRequest {
            bom_table: Some(build_shop06_lining_table(snap)),
            tech_notes: vec![
                "1. 内衬下料分条须避让母材焊缝与管口开孔边缘 ≥ 50 mm，双层橡胶上下层错缝 ≥ 100 mm。".to_string(),
                "2. 接管翻边外缘拉伸减薄率不得超过 20%，施工后执行 100% 电火花检漏验收。".to_string(),
            ],
            ..base
        },
    }
}

fn build_design_data_table(snap: &ResolvedModelSnapshot) -> TableInput {
    TableInput {
        name: "设计数据表".to_string(),
        columns: vec![
            TableColumn::new("项目", 28.0, 56.0),
            TableColumn::new("设计参数值", 40.0, 86.0),
        ],
        rows: vec![
            vec![
                "设备位号/名称".into(),
                format!("{} {}", snap.equipment_tag, snap.equipment_name),
            ],
            vec!["设计规范".into(), snap.design_code.clone()],
            vec!["工作介质".into(), snap.medium.clone()],
            vec![
                "设计压力 / 温度".into(),
                format!(
                    "{:.2} MPa / {:.0} ℃",
                    snap.design_pressure_mpa, snap.design_temp_c
                ),
            ],
            vec![
                "最大直径 / 总长".into(),
                format!(
                    "Φ{:.0} mm / {:.0} mm",
                    snap.max_diameter_mm, snap.total_length_mm
                ),
            ],
            vec![
                "全容积 / 净重".into(),
                format!(
                    "{:.2} m³ / {:.0} kg",
                    snap.internal_vol_m3, snap.dry_weight_kg
                ),
            ],
            vec![
                "操作重 / 充水重".into(),
                format!(
                    "{:.0} kg / {:.0} kg",
                    snap.operating_weight_kg, snap.hydro_weight_kg
                ),
            ],
            vec!["防腐内衬".into(), snap.lining_summary.clone()],
        ],
        allow_pagination: true,
    }
}

fn build_nozzle_table(snap: &ResolvedModelSnapshot) -> TableInput {
    let rows = if snap.nozzles.is_empty() {
        vec![vec![
            "-".into(),
            "-".into(),
            "无接管".into(),
            "-".into(),
            "-".into(),
        ]]
    } else {
        snap.nozzles
            .iter()
            .map(|n| {
                vec![
                    n.tag.clone(),
                    format!("DN{:.0}", n.dn_mm),
                    n.flange_spec.clone(),
                    format!("{:.0}° / EL{:.0}", n.angle_deg, n.global_el_mm),
                    n.purpose.clone(),
                ]
            })
            .collect()
    };
    TableInput {
        name: "管口表".to_string(),
        columns: vec![
            TableColumn::new("位号", 14.0, 20.0),
            TableColumn::new("公称直径", 16.0, 22.0),
            TableColumn::new("法兰标准/型式", 36.0, 62.0),
            TableColumn::new("方位/标高", 24.0, 42.0),
            TableColumn::new("用途", 24.0, 46.0),
        ],
        rows,
        allow_pagination: true,
    }
}

fn build_bom_table(snap: &ResolvedModelSnapshot) -> TableInput {
    let rows = snap
        .bom_rows
        .iter()
        .map(|b| {
            vec![
                b.item_no.clone(),
                b.name.clone(),
                b.spec.clone(),
                b.material.clone(),
                b.qty.to_string(),
                format!("{:.1}", b.weight_kg),
            ]
        })
        .collect();
    TableInput {
        name: "唯一件号 BOM 明细表".to_string(),
        columns: vec![
            TableColumn::new("件号", 18.0, 24.0),
            TableColumn::new("名称", 28.0, 52.0),
            TableColumn::new("规格尺寸", 36.0, 66.0),
            TableColumn::new("材料", 20.0, 32.0),
            TableColumn::new("数量", 12.0, 14.0),
            TableColumn::new("单重kg", 16.0, 22.0),
        ],
        rows,
        allow_pagination: true,
    }
}

fn build_engineering_tech_notes(snap: &ResolvedModelSnapshot) -> Vec<String> {
    vec![
        format!(
            "1. 本设备按 {} 及 TSG 21 制造、检验和验收，图面与三维模型来自同一解析快照。",
            snap.design_code
        ),
        format!(
            "2. 设计压力 {:.2} MPa，设计温度 {:.0} ℃，充水试压总重 {:.0} kg，水压试验保压 ≥ 30 min。",
            snap.design_pressure_mpa, snap.design_temp_c, snap.hydro_weight_kg
        ),
        "3. 全部 A/B 类对接焊缝与 C/D 类接头须按 B-03 焊缝探伤图对应比例完成 RT/UT/MT/PT 检测。"
            .to_string(),
        "4. 独立土建基础地脚螺栓定位与偏心支座反力详见 A-02 独立基础提资图。".to_string(),
    ]
}

fn build_foundation_load_table(snap: &ResolvedModelSnapshot) -> TableInput {
    let f = &snap.foundation;
    let mut rows = vec![
        vec!["支承型式".into(), f.support_kind.label().to_string()],
        vec![
            "设备空重 / 干荷载".into(),
            format!("{:.0} kg / {:.2} kN", f.dry_weight_kg, f.dry_load_kn),
        ],
        vec![
            "操作重 / 操作荷载".into(),
            format!(
                "{:.0} kg / {:.2} kN",
                f.operating_weight_kg, f.operating_load_kn
            ),
        ],
        vec![
            "充水重 / 试压荷载".into(),
            format!(
                "{:.0} kg / {:.2} kN",
                f.hydro_test_weight_kg, f.hydro_test_load_kn
            ),
        ],
        vec![
            "质心坐标 (X,Y,Z)".into(),
            format!(
                "({:.0}, {:.0}, {:.0}) mm",
                f.center_of_gravity_mm[0], f.center_of_gravity_mm[1], f.center_of_gravity_mm[2]
            ),
        ],
    ];
    for (name, op_kn, hy_kn) in &snap.saddle_reactions_kn {
        rows.push(vec![
            format!("{name} 反力"),
            format!("操作 {:.2} kN / 试压 {:.2} kN", op_kn, hy_kn),
        ]);
    }
    TableInput {
        name: "基础荷载与支座反力表".to_string(),
        columns: vec![
            TableColumn::new("荷载工况项", 30.0, 56.0),
            TableColumn::new("实算荷载值", 48.0, 96.0),
        ],
        rows,
        allow_pagination: true,
    }
}

fn build_foundation_anchor_table(snap: &ResolvedModelSnapshot) -> TableInput {
    let f = &snap.foundation;
    let rows = if !f.saddles.is_empty() {
        f.saddles
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let role = if s.is_sliding {
                    "滑动端 S(长圆孔)"
                } else {
                    "固定端 F(圆孔)"
                };
                vec![
                    format!("S{}", i + 1),
                    role.to_string(),
                    format!("X={:.0}", s.axial_x_mm),
                    format!("{:.0}×{:.0}", s.width_mm, s.base_length_mm),
                    format!(
                        "{}×{} (孔Φ{:.0}/槽{:.0})",
                        s.bolts_per_saddle, s.bolt_size, s.bolt_hole_dia_mm, s.slot_length_mm
                    ),
                ]
            })
            .collect()
    } else {
        vec![vec![
            "BASE-1".into(),
            f.support_kind.label().to_string(),
            format!("BCD Φ{:.0}", f.bcd_mm),
            format!("外径 Φ{:.0}", f.base_outer_dia_mm),
            format!("{}×{}", f.anchor_bolt_count, f.anchor_bolt_size),
        ]]
    };
    TableInput {
        name: "地脚螺栓孔定位坐标表".to_string(),
        columns: vec![
            TableColumn::new("编号", 14.0, 20.0),
            TableColumn::new("支座端型", 26.0, 44.0),
            TableColumn::new("基准定位", 22.0, 34.0),
            TableColumn::new("底板/环尺寸", 24.0, 38.0),
            TableColumn::new("地脚螺栓与孔槽", 34.0, 62.0),
        ],
        rows,
        allow_pagination: true,
    }
}

fn build_shop01_unfold_table(snap: &ResolvedModelSnapshot) -> TableInput {
    let rows = if snap.unfold_plates.is_empty() {
        vec![vec![
            "-".into(),
            "-".into(),
            "-".into(),
            "无展开壳体".into(),
            "-".into(),
        ]]
    } else {
        snap.unfold_plates
            .iter()
            .map(|p| {
                vec![
                    p.name.clone(),
                    format!("{} δ={:.0}", p.material, p.thickness_mm),
                    format!("{:.0}×{:.0}", p.net_width_mm, p.net_length_mm),
                    format!(
                        "{:.0} / {:.0}×{:.0}",
                        p.unfold_theory_mm, p.cut_width_mm, p.cut_length_mm
                    ),
                    p.note.clone(),
                ]
            })
            .collect()
    };
    TableInput {
        name: "展开排板与下料余量表".to_string(),
        columns: vec![
            TableColumn::new("构件", 22.0, 38.0),
            TableColumn::new("材质/厚", 20.0, 34.0),
            TableColumn::new("净尺寸mm", 24.0, 40.0),
            TableColumn::new("展开值 / 下料尺寸mm", 34.0, 58.0),
            TableColumn::new("工艺备注", 28.0, 54.0),
        ],
        rows,
        allow_pagination: true,
    }
}

fn build_shop02_nozzle_table(snap: &ResolvedModelSnapshot) -> TableInput {
    let rows = if snap.nozzles.is_empty() {
        vec![vec![
            "-".into(),
            "-".into(),
            "-".into(),
            "无接管".into(),
            "-".into(),
        ]]
    } else {
        snap.nozzles
            .iter()
            .map(|n| {
                let repad = if n.has_repad {
                    format!(
                        "Φ{:.0}/Φ{:.0} δ={:.0}",
                        n.repad_od_mm,
                        n.pipe_od_mm + 2.0,
                        n.repad_thk_mm
                    )
                } else {
                    "无".to_string()
                };
                vec![
                    n.tag.clone(),
                    format!("DN{:.0} Φ{:.1}×{:.1}", n.dn_mm, n.pipe_od_mm, n.wall_mm),
                    format!("{:.1} mm", n.net_length_mm),
                    format!("e={:.0} / 外伸{:.0}", n.eccentricity_mm, n.projection_mm),
                    repad,
                ]
            })
            .collect()
    };
    TableInput {
        name: "接管净长 Lnet 与补强圈毛坯表".to_string(),
        columns: vec![
            TableColumn::new("管口", 14.0, 20.0),
            TableColumn::new("钢管规格", 26.0, 42.0),
            TableColumn::new("净长 Lnet", 18.0, 28.0),
            TableColumn::new("偏心/总外伸", 24.0, 40.0),
            TableColumn::new("补强圈毛坯", 28.0, 50.0),
        ],
        rows,
        allow_pagination: true,
    }
}

fn build_shop03_weld_table(snap: &ResolvedModelSnapshot) -> TableInput {
    let rows = if snap.welds.is_empty() {
        vec![vec![
            "-".into(),
            "-".into(),
            "无焊缝".into(),
            "-".into(),
            "-".into(),
        ]]
    } else {
        snap.welds
            .iter()
            .map(|w| {
                vec![
                    w.code.clone(),
                    w.weld_class.clone(),
                    format!("{} ({})", w.part_name, w.material),
                    format!(
                        "δ={:.0} L={:.0} ({})",
                        w.thickness_mm, w.length_mm, w.position
                    ),
                    w.ndt_spec.clone(),
                ]
            })
            .collect()
    };
    TableInput {
        name: "焊缝编号(A/B/C/D)与 NDT 探伤台账".to_string(),
        columns: vec![
            TableColumn::new("焊缝号", 14.0, 20.0),
            TableColumn::new("类别", 20.0, 32.0),
            TableColumn::new("所属构件", 26.0, 44.0),
            TableColumn::new("焊缝长与位置", 32.0, 58.0),
            TableColumn::new("NDT 探伤比例", 28.0, 52.0),
        ],
        rows,
        allow_pagination: true,
    }
}

fn build_shop04_fitup_table(snap: &ResolvedModelSnapshot) -> TableInput {
    let rows = if snap.nozzles.is_empty() {
        vec![vec![
            "-".into(),
            "0° 基准线".into(),
            "EL 0".into(),
            "S=0".into(),
            "无放线管口".into(),
        ]]
    } else {
        snap.nozzles
            .iter()
            .map(|n| {
                vec![
                    n.tag.clone(),
                    format!("{:.1}°", n.angle_deg),
                    format!("EL {:.0} mm", n.global_el_mm),
                    format!("S={:.0} mm", n.arc_s_mm),
                    format!("外伸 {:.0} / 密封面 {}", n.projection_mm, n.facing),
                ]
            })
            .collect()
    };
    TableInput {
        name: "铆焊组装放线坐标表（统一 0° 与环缝基准）".to_string(),
        columns: vec![
            TableColumn::new("位号", 14.0, 22.0),
            TableColumn::new("顺时针方位", 20.0, 30.0),
            TableColumn::new("基准标高", 22.0, 34.0),
            TableColumn::new("外壁弧长 S", 22.0, 36.0),
            TableColumn::new("组对控制尺寸", 30.0, 58.0),
        ],
        rows,
        allow_pagination: true,
    }
}

fn build_shop05_machining_table(snap: &ResolvedModelSnapshot) -> TableInput {
    let mut rows = Vec::new();
    if let Some(ts) = &snap.tubesheet_layout {
        rows.push(vec![
            ts.name.clone(),
            format!(
                "Φ{:.1}×{:.0} ({})",
                ts.outer_dia_mm, ts.thickness_mm, ts.material
            ),
            format!(
                "全孔 {} 孔 (P={:.1})",
                ts.all_holes_xy_mm.len(),
                ts.pitch_mm
            ),
            format!(
                "管孔 Φ{:.1} / 限定圆 Φ{:.0}",
                ts.tube_od_mm, ts.limit_dia_mm
            ),
        ]);
        rows.push(vec![
            "弓形折流板".to_string(),
            format!("Φ{:.1}×{:.0}", ts.baffle_od_mm, ts.baffle_thickness_mm),
            format!("同源裁孔 {} 孔", ts.baffle_holes_xy_mm.len()),
            format!("切口率 {:.0}%", ts.baffle_cut_ratio * 100.0),
        ]);
        for (idx, &(x, y)) in ts.all_holes_xy_mm.iter().take(12).enumerate() {
            rows.push(vec![
                format!("H{:04}", idx + 1),
                "管板/折流板同源孔".to_string(),
                format!("X={x:+.2} mm"),
                format!("Y={y:+.2} mm"),
            ]);
        }
    }
    for (idx, s) in snap.foundation.saddles.iter().enumerate() {
        let role = if s.is_sliding {
            "滑动端单件 S"
        } else {
            "固定端单件 F"
        };
        rows.push(vec![
            format!("S{} {}", idx + 1, role),
            format!("底板 {:.0}×{:.0}", s.width_mm, s.base_length_mm),
            format!(
                "孔距 {:.0} ({}×{})",
                s.bolt_spacing_l_mm, s.bolts_per_saddle, s.bolt_size
            ),
            if s.is_sliding {
                format!("长圆槽 Φ{:.0}×{:.0}", s.bolt_hole_dia_mm, s.slot_length_mm)
            } else {
                format!("固定圆孔 Φ{:.0}", s.bolt_hole_dia_mm)
            },
        ]);
    }
    if rows.is_empty() {
        rows.push(vec![
            "主体机加件".into(),
            format!("最大径 Φ{:.0}", snap.max_diameter_mm),
            "同源加工面".into(),
            "按 GB/T 150.4 检验".into(),
        ]);
    }
    TableInput {
        name: "机加与支座单件同源加工表".to_string(),
        columns: vec![
            TableColumn::new("单件/孔号", 22.0, 36.0),
            TableColumn::new("同源规格", 28.0, 52.0),
            TableColumn::new("孔阵/孔距参数", 28.0, 50.0),
            TableColumn::new("加工与槽孔明细", 30.0, 58.0),
        ],
        rows,
        allow_pagination: true,
    }
}

fn build_shop06_lining_table(snap: &ResolvedModelSnapshot) -> TableInput {
    let mut rows = Vec::new();
    for s in &snap.lining_strips {
        rows.push(vec![
            s.strip_id.clone(),
            format!("第{}层 / {:.1}°", s.layer, s.start_angle_deg),
            format!("净宽 {:.0} / 毛宽 {:.0}", s.net_width_mm, s.gross_width_mm),
            format!("下料长 {:.0} mm", s.gross_length_mm),
            s.note.clone(),
        ]);
    }
    for f in &snap.lining_flares {
        rows.push(vec![
            format!("翻边 {}", f.nozzle_tag),
            format!("唇口 Φ{:.0}", f.lip_od_mm),
            format!("展开长 {:.0} mm", f.axial_len_mm),
            format!("减薄率 {:.1}%", f.thinning_pct),
            if f.ok {
                "减薄合规(≤20%)"
            } else {
                "超限需预热成型"
            }
            .to_string(),
        ]);
    }
    if rows.is_empty() {
        rows.push(vec![
            "-".into(),
            "无内衬".into(),
            "-".into(),
            "-".into(),
            "本设备未启用内衬防腐工序".into(),
        ]);
    }
    TableInput {
        name: "湖阳内衬分条/错缝/翻边下料表".to_string(),
        columns: vec![
            TableColumn::new("编号", 18.0, 28.0),
            TableColumn::new("层次/方位", 20.0, 32.0),
            TableColumn::new("分条/翻边尺寸", 28.0, 48.0),
            TableColumn::new("下料/减薄", 22.0, 38.0),
            TableColumn::new("施工与检漏要求", 28.0, 56.0),
        ],
        rows,
        allow_pagination: true,
    }
}
