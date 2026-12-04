use super::{ActiveDialog, resolve_active_assembly_index};
use crate::PvStudioApp;
use pv_model::{MainComponent, MainComponentKind, NodeId, PvDocument};

fn selected_main(doc: &PvDocument, node: NodeId) -> Option<&MainComponent> {
    doc.find_main(node).or_else(|| {
        doc.assemblies
            .iter()
            .flat_map(|assembly| &assembly.main_chain)
            .find(|main| {
                main.attachments
                    .iter()
                    .any(|attachment| attachment.id == node)
            })
    })
}

pub(crate) fn resolve_target_main_id(app: &PvStudioApp) -> Option<NodeId> {
    let tab = app.engine.current()?;
    if let Some(main) = tab
        .selected_node
        .and_then(|node| selected_main(&tab.doc, node))
    {
        return Some(main.id);
    }
    let target = |index: usize| {
        let chain = &tab.doc.assemblies.get(index)?.main_chain;
        chain
            .iter()
            .find(|main| matches!(main.kind, MainComponentKind::Cylinder { .. }))
            .or_else(|| chain.first())
            .map(|main| main.id)
    };
    target(resolve_active_assembly_index(app)).or_else(|| target(0))
}

impl PvStudioApp {
    /// 推荐衔接内径优先取选中构件，其次取当前装配点末节。
    #[must_use]
    pub fn suggested_diameter_mm(&self) -> f64 {
        self.engine
            .current()
            .and_then(|tab| {
                tab.selected_node
                    .and_then(|node| selected_main(&tab.doc, node))
                    .or_else(|| {
                        tab.doc
                            .assemblies
                            .get(resolve_active_assembly_index(self))
                            .and_then(|assembly| assembly.main_chain.last())
                    })
                    .or_else(|| {
                        tab.doc
                            .assemblies
                            .first()
                            .and_then(|assembly| assembly.main_chain.last())
                    })
            })
            .map_or(1200.0, |main| main.kind.end_diameter_mm())
    }
}

impl ActiveDialog {
    /// 新建主构件继承装配点末节的壁厚，并按已有构件选择封头朝向。
    pub(crate) fn apply_modeling_context(&mut self, app: &PvStudioApp) {
        let Some(tab) = app.engine.current() else {
            return;
        };
        let last = tab
            .doc
            .assemblies
            .get(resolve_active_assembly_index(app))
            .and_then(|assembly| assembly.main_chain.last());
        let flipped_default =
            last.is_none_or(|main| matches!(main.kind, MainComponentKind::Skirt { .. }));
        let thickness = last
            .and_then(|main| main.kind.nominal_thickness_mm())
            .filter(|value| value.is_finite() && *value > 0.0);
        match self {
            Self::EllipticalHead {
                edit_id: None,
                flipped,
                thickness_mm,
                blank_thickness_mm,
                ..
            } => {
                *flipped = flipped_default;
                if let Some(thickness) = thickness {
                    let forming_allowance = (*blank_thickness_mm - *thickness_mm).max(0.0);
                    *thickness_mm = thickness;
                    *blank_thickness_mm = thickness + forming_allowance;
                }
            }
            Self::SphericalDishedHead {
                edit_id: None,
                flipped,
                thickness_mm,
                ..
            } => {
                *flipped = flipped_default;
                if let Some(thickness) = thickness {
                    *thickness_mm = thickness;
                }
            }
            Self::Cylinder {
                edit_id: None,
                thickness_mm,
                ..
            }
            | Self::Cone {
                edit_id: None,
                thickness_mm,
                ..
            } => {
                if let Some(thickness) = thickness {
                    *thickness_mm = thickness;
                }
            }
            _ => {}
        }
    }
}
