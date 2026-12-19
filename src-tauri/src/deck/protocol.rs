//! The deck's JSON protocol (version 1), shared by the WebSocket and the
//! Cockpit window's local transport.
//!
//! Every message is an object with a `type` tag in `snake_case`. A `hello`
//! may arrive again at any time (for example when the game's allowlist
//! changes): the client treats it as a full resync, and the server follows it
//! with the complete field set and context.

use std::collections::BTreeMap;

use sc_field_catalog::{Access, Kind};
use serde::{Deserialize, Serialize};

use super::actions::{AllowedAction, PressStatus};
use super::context::GameContext;
use super::fields::FieldValue;
use super::layout::{field_ids, Layout};
use crate::telemetry::TelemetryStatus;

pub const PROTOCOL_VERSION: u32 = 1;

/// Client → server.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientMsg {
    /// First message of a paired device.
    Auth { token: String },
    /// First message of a new device: the QR secret or the manual code.
    Pair {
        secret_or_code: String,
        device_name: String,
    },
    /// One deliberate press. `hold_ms` is the measured hold of a holdable action.
    Press {
        press_id: String,
        action: String,
        #[serde(default)]
        hold_ms: Option<u32>,
    },
    /// The page the user picked by hand (informational).
    Page { name: String },
}

/// Server → client.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerMsg {
    Hello {
        protocol: u32,
        layout: Layout,
        fields: Vec<FieldMeta>,
        actions: Vec<AllowedAction>,
        status: TelemetryStatus,
        actions_enabled: bool,
    },
    Paired {
        token: String,
        device_id: String,
    },
    AuthFailed {
        reason: AuthFailure,
    },
    /// The device was removed in Penguin Citizen; the socket closes next.
    Revoked,
    Status {
        status: TelemetryStatus,
    },
    /// Changed fields only.
    Fields {
        values: BTreeMap<String, FieldValue>,
    },
    /// `page` is `None` while the page should stay as it is (dead, unknown).
    Context {
        page: Option<String>,
        context: GameContext,
    },
    ActionResult {
        press_id: String,
        status: PressStatus,
    },
}

/// Why authentication or pairing failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AuthFailure {
    /// A message other than `auth`/`pair` before authentication. The socket closes.
    Unauthenticated,
    /// Unknown or revoked token. The socket closes.
    InvalidToken,
    /// Wrong secret or code; another attempt is allowed.
    InvalidCode,
    /// The pairing offer expired.
    Expired,
    /// Too many wrong codes; a new pairing must be started in Penguin Citizen.
    Locked,
    /// No pairing is in progress.
    NoPairing,
    /// The device could not be saved.
    Internal,
}

/// How a key can change a field in the game.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FieldAccess {
    ReadOnly,
    Toggle { action: String, invert: bool },
    Cycle { forward: String, back: String },
}

/// Catalog metadata of one field the layout shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FieldMeta {
    pub id: String,
    pub label: String,
    pub long_label: Option<String>,
    pub unit: Option<String>,
    /// `scalar`, `ratio01`, `gauge`, `enum`, `bool` or `count`.
    pub kind: String,
    pub access: FieldAccess,
}

fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Scalar => "scalar",
        Kind::Ratio01 => "ratio01",
        Kind::Gauge => "gauge",
        Kind::Enum => "enum",
        Kind::Bool => "bool",
        Kind::Count => "count",
    }
}

/// Metadata for every catalog field `layout` uses. Ids unknown to the
/// catalog are left out.
pub fn field_meta(layout: &Layout) -> Vec<FieldMeta> {
    field_ids(layout)
        .into_iter()
        .filter_map(sc_field_catalog::field)
        .map(|def| FieldMeta {
            id: def.id.to_owned(),
            label: def.label.to_owned(),
            long_label: def.long_label.map(str::to_owned),
            unit: def.unit.map(str::to_owned),
            kind: kind_name(def.kind).to_owned(),
            access: match def.access {
                Access::ReadOnly => FieldAccess::ReadOnly,
                Access::Toggle { action, invert } => FieldAccess::Toggle {
                    action: action.to_owned(),
                    invert,
                },
                Access::Cycle { forward, back } => FieldAccess::Cycle {
                    forward: forward.to_owned(),
                    back: back.to_owned(),
                },
            },
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::deck::layout::default_layout;
    use serde_json::json;

    #[test]
    fn client_messages_parse() {
        let parse = |v: serde_json::Value| serde_json::from_value::<ClientMsg>(v).unwrap();
        assert_eq!(
            parse(json!({"type": "auth", "token": "t"})),
            ClientMsg::Auth { token: "t".into() }
        );
        assert_eq!(
            parse(json!({"type": "pair", "secret_or_code": "ABC234", "device_name": "Tab"})),
            ClientMsg::Pair {
                secret_or_code: "ABC234".into(),
                device_name: "Tab".into()
            }
        );
        assert_eq!(
            parse(json!({"type": "press", "press_id": "p1", "action": "a"})),
            ClientMsg::Press {
                press_id: "p1".into(),
                action: "a".into(),
                hold_ms: None
            }
        );
        assert_eq!(
            parse(json!({"type": "page", "name": "SHIP"})),
            ClientMsg::Page { name: "SHIP".into() }
        );
        assert!(serde_json::from_value::<ClientMsg>(json!({"type": "nope"})).is_err());
    }

    #[test]
    fn server_messages_are_tagged_snake_case() {
        let v = serde_json::to_value(ServerMsg::ActionResult {
            press_id: "p1".into(),
            status: PressStatus::Duplicate,
        })
        .unwrap();
        assert_eq!(v, json!({"type": "action_result", "press_id": "p1", "status": "duplicate"}));
        let v = serde_json::to_value(ServerMsg::AuthFailed {
            reason: AuthFailure::InvalidToken,
        })
        .unwrap();
        assert_eq!(v, json!({"type": "auth_failed", "reason": "invalid_token"}));
        assert_eq!(serde_json::to_value(ServerMsg::Revoked).unwrap(), json!({"type": "revoked"}));
    }

    #[test]
    fn field_meta_covers_known_layout_fields() {
        let layout = default_layout();
        let meta = field_meta(&layout);
        assert!(!meta.is_empty());
        let ids: Vec<&str> = meta.iter().map(|m| m.id.as_str()).collect();
        for id in field_ids(&layout) {
            if sc_field_catalog::field(id).is_some() {
                assert!(ids.contains(&id), "{id}");
            }
        }
        let coupled = meta.iter().find(|m| m.id == "ifcs_coupled");
        if let Some(m) = coupled {
            assert!(matches!(m.access, FieldAccess::Toggle { invert: true, .. }));
        }
    }
}
