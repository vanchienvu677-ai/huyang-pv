use std::collections::HashMap;

use pv_model::{AttachmentExtraSpec, NodeId, PvDocument};
use serde_json::{Value, json};

use super::GhpvNode;

const KEY: &str = "PV_ATT_EXTRA_JSON";
const VERSION: u64 = 1;

pub(super) fn export_snapshot(doc: &PvDocument, id: NodeId) -> HashMap<String, Value> {
    let extra = doc.get_attachment_extra(id);
    if extra.is_empty() {
        return HashMap::new();
    }
    serde_json::to_value(extra).map_or_else(
        |_| HashMap::new(),
        |spec| {
            HashMap::from([(
                KEY.to_string(),
                json!({ "schema_version": VERSION, "spec": spec }),
            )])
        },
    )
}

pub(super) fn persisted_attachment_extra(node: &GhpvNode) -> Option<AttachmentExtraSpec> {
    decode_snapshot(node.user_def_data.as_ref()?.get(KEY)?)
}

fn decode_snapshot(raw: &Value) -> Option<AttachmentExtraSpec> {
    match raw {
        Value::String(text) => serde_json::from_str(text).ok(),
        object if let Some(version) = object.get("schema_version") => {
            if version.as_u64() != Some(VERSION) {
                return None;
            }
            serde_json::from_value(object.get("spec")?.clone()).ok()
        }
        object => serde_json::from_value(object.clone()).ok(),
    }
    .filter(|extra: &AttachmentExtraSpec| !extra.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ghpv::{export_ghpv_bytes, parse_ghpv_bytes_with_report};
    use pv_model::AttachmentKind;

    #[test]
    fn attachment_extra_survives_ghpv_roundtrip() -> Result<(), Box<dyn std::error::Error>> {
        fn find_nozzle(doc: &PvDocument) -> Option<NodeId> {
            doc.assemblies
                .iter()
                .flat_map(|ap| &ap.main_chain)
                .flat_map(|main| &main.attachments)
                .find(|att| matches!(att.kind, AttachmentKind::Nozzle { .. }))
                .map(|att| att.id)
        }
        let mut doc = pv_model::presets::preset_3e_128_kettle_exchanger();
        let id = find_nozzle(&doc).ok_or("missing preset nozzle")?;
        let extra = AttachmentExtraSpec {
            coil_radius_mm: 158.0,
            coil_outlet_angle_deg: 25.0,
            count_hint: 3,
            sub_mode: "coil_nozzle".to_string(),
            ..Default::default()
        };
        assert!(export_snapshot(&doc, id).is_empty());
        doc.set_attachment_extra(id, &extra);
        let bytes = export_ghpv_bytes(&doc)?;
        let (back, _) = parse_ghpv_bytes_with_report(&bytes, "ATT-EXTRA-RT")?;
        assert_eq!(
            back.get_attachment_extra(find_nozzle(&back).ok_or("missing imported nozzle")?),
            extra
        );
        Ok(())
    }

    #[test]
    fn snapshot_decoder_accepts_legacy_and_rejects_unknown_versions() {
        let fields = json!({ "count_hint": 3 });
        for value in [
            fields.clone(),
            json!(fields.to_string()),
            json!({ "schema_version": VERSION, "spec": fields }),
        ] {
            assert_eq!(
                decode_snapshot(&value).map(|extra| extra.count_hint),
                Some(3)
            );
        }
        for value in [
            json!({}),
            json!("{"),
            json!({ "schema_version": 99, "spec": { "count_hint": 3 } }),
        ] {
            assert!(decode_snapshot(&value).is_none());
        }
    }
}
