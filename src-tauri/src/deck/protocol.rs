//! The deck's JSON protocol (version 1), shared by the WebSocket and the
//! Cockpit window's local transport.
//!
//! Every message is an object with a `type` tag in `snake_case`. A `hello`
//! may arrive again at any time (for example when the game's allowlist
//! changes): the client treats it as a full resync, and the server follows it
//! with the complete field set and context.

use std::collections::BTreeMap;
use std::fmt;

use sc_field_catalog::{Access, Kind};
use serde::{Deserialize, Serialize};

use super::actions::{AllowedAction, PressStatus};
use super::context::GameContext;
use super::contract::ContractInfo;
use super::fields::FieldValue;
use super::layout::{field_ids, Layout};
use crate::telemetry::TelemetryStatus;

pub const PROTOCOL_VERSION: u32 = 1;

const REDACTED: &str = "<redacted>";

/// Client → server. `Debug` redacts the token and the pairing secret.
#[derive(Clone, PartialEq, Eq, Deserialize)]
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

impl fmt::Debug for ClientMsg {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Auth { .. } => f.debug_struct("Auth").field("token", &REDACTED).finish(),
            Self::Pair { device_name, .. } => f
                .debug_struct("Pair")
                .field("secret_or_code", &REDACTED)
                .field("device_name", device_name)
                .finish(),
            Self::Press {
                press_id,
                action,
                hold_ms,
            } => f
                .debug_struct("Press")
                .field("press_id", press_id)
                .field("action", action)
                .field("hold_ms", hold_ms)
                .finish(),
            Self::Page { name } => f.debug_struct("Page").field("name", name).finish(),
        }
    }
}

/// Server → client. `Debug` redacts the device token of `Paired`.
#[derive(Clone, PartialEq, Serialize)]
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
    /// The tracked contract, `None` when the player tracks none. Sent after
    /// every `hello` and when it changes. `now_unix_ms` is this computer's
    /// clock, so the countdown is right on a device whose clock is not.
    Contract {
        contract: Option<ContractInfo>,
        now_unix_ms: i64,
    },
    ActionResult {
        press_id: String,
        status: PressStatus,
    },
}

impl fmt::Debug for ServerMsg {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Hello {
                protocol,
                layout,
                fields,
                actions,
                status,
                actions_enabled,
            } => f
                .debug_struct("Hello")
                .field("protocol", protocol)
                .field("layout", layout)
                .field("fields", fields)
                .field("actions", actions)
                .field("status", status)
                .field("actions_enabled", actions_enabled)
                .finish(),
            Self::Paired { device_id, .. } => f
                .debug_struct("Paired")
                .field("token", &REDACTED)
                .field("device_id", device_id)
                .finish(),
            Self::AuthFailed { reason } => f.debug_struct("AuthFailed").field("reason", reason).finish(),
            Self::Revoked => f.write_str("Revoked"),
            Self::Status { status } => f.debug_struct("Status").field("status", status).finish(),
            Self::Fields { values } => f.debug_struct("Fields").field("values", values).finish(),
            Self::Context { page, context } => f
                .debug_struct("Context")
                .field("page", page)
                .field("context", context)
                .finish(),
            Self::Contract { contract, now_unix_ms } => f
                .debug_struct("Contract")
                .field("contract", contract)
                .field("now_unix_ms", now_unix_ms)
                .finish(),
            Self::ActionResult { press_id, status } => f
                .debug_struct("ActionResult")
                .field("press_id", press_id)
                .field("status", status)
                .finish(),
        }
    }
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
    fn debug_redacts_tokens_and_secrets() {
        let texts = [
            format!("{:?}", ClientMsg::Auth { token: "tok-SECRET".into() }),
            format!(
                "{:?}",
                ClientMsg::Pair {
                    secret_or_code: "code-SECRET".into(),
                    device_name: "Tab".into()
                }
            ),
            format!(
                "{:?}",
                ServerMsg::Paired {
                    token: "tok-SECRET".into(),
                    device_id: "dev-1".into()
                }
            ),
        ];
        for text in &texts {
            assert!(!text.contains("SECRET"), "{text}");
            assert!(text.contains("<redacted>"), "{text}");
        }
        assert!(texts[1].contains("Tab") && texts[2].contains("dev-1"), "{texts:?}");
        let press = ClientMsg::Press {
            press_id: "p1".into(),
            action: "a".into(),
            hold_ms: Some(5),
        };
        assert!(format!("{press:?}").contains("p1"));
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
