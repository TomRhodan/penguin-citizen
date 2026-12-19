//! Catalog-formatted field values for the deck, and change tracking so each
//! client only receives fields whose display changed.

use std::collections::BTreeMap;

use sc_field_catalog::{format, Access, FieldDef, Kind, Surface, Value, NO_DATA};
use sc_telemetry_proto::v1::TelemetryStreamResponse;
use serde::{Deserialize, Serialize};

/// One field as the deck shows it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FieldValue {
    /// Display text from the catalog formatter; [`NO_DATA`] when absent.
    pub text: String,
    /// The shown number for numeric fields (after the catalog's transform).
    pub value: Option<f64>,
    /// `"on"`/`"off"` for toggle fields (invert applied), else the enum state
    /// name (e.g. `NOMINAL`) for enum fields.
    pub state: Option<String>,
}

impl FieldValue {
    fn no_data() -> Self {
        FieldValue {
            text: NO_DATA.to_owned(),
            value: None,
            state: None,
        }
    }
}

/// Reads `ids` from `frame`. Ids that are absent from the frame or unknown
/// to the catalog map to [`NO_DATA`].
#[allow(dead_code)] // used from Task 6
pub fn read_fields(frame: &TelemetryStreamResponse, ids: &[&str]) -> BTreeMap<String, FieldValue> {
    ids.iter()
        .map(|&id| {
            let value = sc_field_catalog::field(id)
                .and_then(|def| def.read(frame).map(|v| field_value(def, v)))
                .unwrap_or_else(FieldValue::no_data);
            (id.to_owned(), value)
        })
        .collect()
}

fn field_value(def: &FieldDef, value: Value<'_>) -> FieldValue {
    FieldValue {
        text: format(def, value, Surface::Touch),
        value: number(def, value),
        state: match def.access {
            Access::Toggle { invert, .. } => toggle_on(value).map(|on| on_off(on != invert)),
            _ => match value {
                Value::Enum { name, .. } => name
                    .filter(|n| *n != "UNSPECIFIED")
                    .map(str::to_owned),
                _ => None,
            },
        },
    }
}

/// The number the text shows, following the formatter's rules: `None` where
/// the text is a sentinel word, zero inside the deadband.
fn number(def: &FieldDef, value: Value<'_>) -> Option<f64> {
    if !matches!(def.kind, Kind::Scalar | Kind::Ratio01 | Kind::Gauge | Kind::Count) {
        return None;
    }
    #[allow(clippy::cast_precision_loss)] // display value only
    let raw = match value {
        Value::F32(v) => f64::from(v),
        Value::I32(v) => f64::from(v),
        Value::U32(v) => f64::from(v),
        Value::I64(v) => v as f64,
        Value::Gauge { current, .. } => f64::from(current),
        _ => return None,
    };
    if !raw.is_finite() || (raw == 0.0 && def.zero_sentinel.is_some()) {
        return None;
    }
    if def
        .sentinel
        .and_then(|s| s.abs_ge)
        .is_some_and(|limit| raw.abs() >= limit)
    {
        return None;
    }
    let shown = raw * def.transform.map_or(1.0, |t| t.multiply);
    if !shown.is_finite() {
        return None;
    }
    Some(if def.deadband.is_some_and(|band| shown.abs() < band) {
        0.0
    } else {
        shown
    })
}

/// Whether a toggle field reads "on", before `invert`. `None` when the state
/// is unknown or the system is not installed.
fn toggle_on(value: Value<'_>) -> Option<bool> {
    match value {
        Value::Bool(v) => Some(v),
        Value::Availability { enabled, active } => enabled.then_some(active),
        Value::Enum { name, .. } => match name? {
            "DEPLOYED" | "DEPLOYING" | "OPENED" | "LOCKED" => Some(true),
            "RETRACTED" | "RETRACTING" | "CLOSED" | "UNLOCKED" => Some(false),
            _ => None,
        },
        _ => None,
    }
}

fn on_off(on: bool) -> String {
    if on { "on" } else { "off" }.to_owned()
}

/// Remembers what a client was last sent and reports only changes.
#[allow(dead_code)] // used from Task 6
#[derive(Debug, Default)]
pub struct DeltaTracker {
    last: BTreeMap<String, FieldValue>,
}

#[allow(dead_code)] // used from Task 6
impl DeltaTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the entries of `now` that differ from what was last seen, and
    /// remembers them. Fields missing from `now` are kept as they were.
    pub fn diff(&mut self, now: BTreeMap<String, FieldValue>) -> BTreeMap<String, FieldValue> {
        let mut changed = BTreeMap::new();
        for (id, value) in now {
            if self.last.get(&id) != Some(&value) {
                self.last.insert(id.clone(), value.clone());
                changed.insert(id, value);
            }
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sc_telemetry_proto::v1::{
        Availability, VehicleFlight, VehicleFlightInstruments, VehicleFlightSettings,
        VehicleFrame, VehicleState,
    };

    fn vehicle(state: VehicleState) -> TelemetryStreamResponse {
        TelemetryStreamResponse {
            vehicle: Some(VehicleFrame { state: Some(state) }),
            ..TelemetryStreamResponse::default()
        }
    }

    fn coupled(active: bool, enabled: bool) -> TelemetryStreamResponse {
        vehicle(VehicleState {
            flight: Some(VehicleFlight {
                settings: Some(VehicleFlightSettings {
                    ifcs_coupled: Some(Availability { enabled, active }),
                    ..VehicleFlightSettings::default()
                }),
                ..VehicleFlight::default()
            }),
            ..VehicleState::default()
        })
    }

    #[test]
    fn toggle_state_respects_invert() {
        // The field reads "coupled"; its block toggles decoupling, so
        // coupled flight shows the block off.
        let on = read_fields(&coupled(true, true), &["ifcs_coupled"]);
        assert_eq!(on["ifcs_coupled"].state.as_deref(), Some("off"));
        assert_eq!(on["ifcs_coupled"].value, None);
        let off = read_fields(&coupled(false, true), &["ifcs_coupled"]);
        assert_eq!(off["ifcs_coupled"].state.as_deref(), Some("on"));
        let missing = read_fields(&coupled(true, false), &["ifcs_coupled"]);
        assert_eq!(missing["ifcs_coupled"].state, None);
        assert_eq!(missing["ifcs_coupled"].text, "N/I");
    }

    #[test]
    fn enum_toggle_and_plain_enum_states() {
        use sc_telemetry_proto::v1::{
            vehicle_annunciator::AnnunciatorState, VehicleAnnunciator,
            VehicleComponentDeploymentState, VehicleFlightState,
        };
        let frame = vehicle(VehicleState {
            flight: Some(VehicleFlight {
                state: Some(VehicleFlightState {
                    gear: Some(VehicleComponentDeploymentState::Deploying as i32),
                    ..VehicleFlightState::default()
                }),
                ..VehicleFlight::default()
            }),
            annunciators: Some(VehicleAnnunciator {
                hit: AnnunciatorState::Nominal as i32,
                ..VehicleAnnunciator::default()
            }),
            lights_enabled: true,
            ..VehicleState::default()
        });
        let fields = read_fields(&frame, &["gear", "ann_hit", "lights"]);
        assert_eq!(fields["gear"].state.as_deref(), Some("on"));
        assert_eq!(fields["ann_hit"].state.as_deref(), Some("NOMINAL"));
        assert_eq!(fields["lights"].state.as_deref(), Some("on"));
    }

    #[test]
    fn scalar_value_is_transformed_number() {
        let frame = vehicle(VehicleState {
            flight: Some(VehicleFlight {
                instruments: Some(VehicleFlightInstruments {
                    speed: 100.0,
                    hydrogen_fuel: 0.5,
                    ..VehicleFlightInstruments::default()
                }),
                ..VehicleFlight::default()
            }),
            ..VehicleState::default()
        });
        let fields = read_fields(&frame, &["speed", "h2_fuel"]);
        let def = sc_field_catalog::field("h2_fuel").unwrap();
        let expected = 0.5 * def.transform.map_or(1.0, |t| t.multiply);
        assert_eq!(fields["h2_fuel"].value, Some(expected));
        assert_eq!(
            fields["h2_fuel"].text,
            format(def, Value::F32(0.5), Surface::Touch)
        );
        assert!(fields["speed"].value.is_some());
        assert_eq!(fields["speed"].state, None);
    }

    #[test]
    fn value_follows_sentinels_and_deadband() {
        use sc_telemetry_proto::v1::{ActorFrame, ActorState};
        let instruments = |altitude, vsi| {
            vehicle(VehicleState {
                flight: Some(VehicleFlight {
                    instruments: Some(VehicleFlightInstruments {
                        altitude: Some(altitude),
                        vertical_speed_indicator: vsi,
                        ..VehicleFlightInstruments::default()
                    }),
                    ..VehicleFlight::default()
                }),
                ..VehicleState::default()
            })
        };
        let fields = read_fields(&instruments(2_000_000.0, 0.01), &["alt", "vsi"]);
        assert_eq!(fields["alt"].value, None, "abs_ge sentinel");
        assert_eq!(fields["vsi"].value, Some(0.0), "inside deadband");
        let broke = TelemetryStreamResponse {
            actor: Some(ActorFrame {
                state: Some(ActorState::default()),
                ..ActorFrame::default()
            }),
            ..TelemetryStreamResponse::default()
        };
        let fields = read_fields(&broke, &["uec", "locomotion"]);
        assert_eq!(fields["uec"].value, None, "zero sentinel");
        assert_eq!(fields["locomotion"].state, None, "UNSPECIFIED");
    }

    #[test]
    fn missing_field_is_no_data() {
        let fields = read_fields(&TelemetryStreamResponse::default(), &["alt", "not_a_field"]);
        for id in ["alt", "not_a_field"] {
            assert_eq!(fields[id], FieldValue::no_data(), "{id}");
        }
    }

    #[test]
    fn delta_returns_only_changes() {
        let fv = |text: &str| FieldValue {
            text: text.into(),
            value: None,
            state: None,
        };
        let map = |pairs: &[(&str, &str)]| -> BTreeMap<String, FieldValue> {
            pairs.iter().map(|(k, v)| ((*k).to_owned(), fv(v))).collect()
        };
        let mut tracker = DeltaTracker::new();
        assert_eq!(tracker.diff(map(&[("a", "1"), ("b", "2")])), map(&[("a", "1"), ("b", "2")]));
        assert_eq!(tracker.diff(map(&[("a", "1"), ("b", "3")])), map(&[("b", "3")]));
        assert_eq!(tracker.diff(map(&[("a", "1")])), map(&[]));
        // "b" was remembered while absent.
        assert_eq!(tracker.diff(map(&[("b", "3"), ("c", "4")])), map(&[("c", "4")]));
    }
}
