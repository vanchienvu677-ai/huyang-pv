//! 典型工程设备预置模板入口（按设备品系分模块组织，保持 `pv_model::presets::*` 公共接口完全兼容）

mod heat_exchangers;
mod heat_exchangers_ext;
mod tanks_and_silos;
mod vessels_and_towers;

pub use heat_exchangers::{preset_3e_128_kettle_exchanger, preset_u_tube_exchanger};
pub use heat_exchangers_ext::{
    preset_aes_floating_head_exchanger, preset_e301_spiral_wound_exchanger,
};
pub use tanks_and_silos::{
    preset_s401_industrial_silo, preset_spherical_tank, preset_t301_atmospheric_storage_tank,
};
pub use vessels_and_towers::{
    preset_pressure_transfer_drum_10m3, preset_v1101_vertical_ptfe_tank, preset_y101_spray_tower,
};

use crate::{AssemblyPoint, LiningSpec, Orientation, ProjectMeta, PvDocument, WorkMode};

pub fn empty_document(index: usize) -> PvDocument {
    let mut doc = PvDocument {
        schema_version: 1,
        title: format!("未命名 {index}*"),
        dirty: true,
        work_mode: WorkMode::Design,
        meta: ProjectMeta::default(),
        lining: LiningSpec::default(),
        assemblies: Vec::new(),
        notes: Vec::new(),
        checkpoints: Vec::new(),
        next_node_id: 10,
        standard_snapshot: None,
    };
    let ap_id = doc.alloc_id();
    doc.assemblies.push(AssemblyPoint {
        id: ap_id,
        name: "装配点1".to_string(),
        origin_mm: [0.0, 0.0, 0.0],
        orientation: Orientation::Vertical,
        custom_frame: None,
        main_chain: Vec::new(),
    });
    doc
}
