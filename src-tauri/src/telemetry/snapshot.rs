//! Maps RSI's telemetry frames and connection status onto the slim,
//! display-only shapes the Cockpit window renders.

use sc_telemetry_client::stream::ConnectionStatus;
use sc_telemetry_proto::v1::{Gauge, TelemetryStreamResponse};
use serde::Serialize;

/// The few live values the Cockpit shows. Fractions are 0–1; every field is
/// `None` when the frame doesn't carry it (menu, on foot, ...), so the UI
/// hides the tile instead of showing a stale value.
#[derive(Serialize, Clone, PartialEq, Debug, Default)]
pub struct CockpitSnapshot {
    pub vehicle_name: Option<String>,
    pub speed_mps: Option<f32>,
    pub hydrogen_fuel: Option<f32>,
    pub quantum_fuel: Option<f32>,
    pub shield_level: Option<f32>,
    pub health: Option<f32>,
    pub oxygen: Option<f32>,
    pub location: Option<String>,
}

/// Connection state as the UI sees it.
#[derive(Serialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum TelemetryStatus {
    Off,
    Waiting,
    Connected,
    Stale,
    WrongPassphrase,
}

/// `current / max`, or `None` when the gauge is missing or `max <= 0`.
fn fraction(g: Option<&Gauge>) -> Option<f32> {
    let g = g?;
    (g.max > 0.0).then(|| g.current / g.max)
}

/// Builds the Cockpit view of one frame. Sections the frame lacks stay `None`.
pub fn snapshot_from_frame(f: &TelemetryStreamResponse) -> CockpitSnapshot {
    let vehicle = f.vehicle.as_ref().and_then(|v| v.state.as_ref());
    let instruments = vehicle
        .and_then(|v| v.flight.as_ref())
        .and_then(|fl| fl.instruments.as_ref());
    let vitals = f.actor.as_ref().and_then(|a| a.vitals.as_ref());
    let location = f
        .actor
        .as_ref()
        .and_then(|a| a.state.as_ref())
        .and_then(|s| s.location.as_ref())
        .map(|l| {
            l.hierarchy
                .iter()
                .map(|n| n.display_name.trim())
                .filter(|n| !n.is_empty())
                .collect::<Vec<_>>()
                .join(" · ")
        })
        .filter(|l| !l.is_empty());

    CockpitSnapshot {
        vehicle_name: vehicle
            .map(|v| v.name.trim())
            .filter(|n| !n.is_empty())
            .map(str::to_string),
        speed_mps: instruments.map(|i| i.speed),
        hydrogen_fuel: instruments.map(|i| i.hydrogen_fuel),
        quantum_fuel: instruments.and_then(|i| i.quantum_fuel),
        shield_level: vehicle.and_then(|v| v.shields.as_ref()).map(|s| s.level),
        health: fraction(vitals.and_then(|v| v.health.as_ref())),
        oxygen: fraction(vitals.and_then(|v| v.oxygen.as_ref())),
        location,
    }
}

/// Maps the client's connection state onto the UI status. Not connected yet
/// (game not running, dialling, backing off) is all "waiting".
pub fn map_status(s: &ConnectionStatus) -> TelemetryStatus {
    match s {
        ConnectionStatus::Disconnected { .. } | ConnectionStatus::Connecting => {
            TelemetryStatus::Waiting
        }
        ConnectionStatus::Connected => TelemetryStatus::Connected,
        ConnectionStatus::Stale => TelemetryStatus::Stale,
        ConnectionStatus::Unauthenticated => TelemetryStatus::WrongPassphrase,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sc_telemetry_proto::v1::{
        ActorFrame, ActorLocation, ActorState, ActorVitals, FrameHeader, LocationName,
        VehicleFlight, VehicleFlightInstruments, VehicleFrame, VehicleShields, VehicleState,
    };

    fn actor(health: Gauge, hierarchy: &[&str]) -> ActorFrame {
        ActorFrame {
            vitals: Some(ActorVitals {
                health: Some(health),
                oxygen: Some(Gauge {
                    current: 3.0,
                    max: 4.0,
                }),
                ..Default::default()
            }),
            state: Some(ActorState {
                location: Some(ActorLocation {
                    hierarchy: hierarchy
                        .iter()
                        .map(|n| LocationName {
                            id: n.to_lowercase(),
                            display_name: (*n).to_string(),
                        })
                        .collect(),
                    ..Default::default()
                }),
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    fn vehicle() -> VehicleFrame {
        VehicleFrame {
            state: Some(VehicleState {
                name: "RSI Aurora Mk I MR".into(),
                shields: Some(VehicleShields {
                    level: 0.92,
                    ..Default::default()
                }),
                flight: Some(VehicleFlight {
                    instruments: Some(VehicleFlightInstruments {
                        speed: 213.0,
                        hydrogen_fuel: 0.78,
                        quantum_fuel: Some(1.0),
                        ..Default::default()
                    }),
                    ..Default::default()
                }),
                ..Default::default()
            }),
        }
    }

    fn half() -> Gauge {
        Gauge {
            current: 50.0,
            max: 100.0,
        }
    }

    #[test]
    fn full_frame_maps_all_fields() {
        let frame = TelemetryStreamResponse {
            header: Some(FrameHeader::default()),
            vehicle: Some(vehicle()),
            actor: Some(actor(half(), &["Stanton", "Crusader"])),
            ..Default::default()
        };
        let s = snapshot_from_frame(&frame);
        assert_eq!(s.vehicle_name.as_deref(), Some("RSI Aurora Mk I MR"));
        assert_eq!(s.speed_mps, Some(213.0));
        assert_eq!(s.hydrogen_fuel, Some(0.78));
        assert_eq!(s.quantum_fuel, Some(1.0));
        assert_eq!(s.shield_level, Some(0.92));
        assert_eq!(s.health, Some(0.5));
        assert_eq!(s.oxygen, Some(0.75));
        assert_eq!(s.location.as_deref(), Some("Stanton · Crusader"));
    }

    #[test]
    fn on_foot_frame_has_no_vehicle_fields() {
        let frame = TelemetryStreamResponse {
            header: Some(FrameHeader::default()),
            actor: Some(actor(half(), &["Stanton"])),
            ..Default::default()
        };
        let s = snapshot_from_frame(&frame);
        assert_eq!(s.vehicle_name, None);
        assert_eq!(s.speed_mps, None);
        assert_eq!(s.hydrogen_fuel, None);
        assert_eq!(s.quantum_fuel, None);
        assert_eq!(s.shield_level, None);
        assert_eq!(s.health, Some(0.5));
        assert_eq!(s.location.as_deref(), Some("Stanton"));
    }

    #[test]
    fn menu_frame_is_empty() {
        let frame = TelemetryStreamResponse {
            header: Some(FrameHeader::default()),
            ..Default::default()
        };
        assert_eq!(snapshot_from_frame(&frame), CockpitSnapshot::default());
    }

    #[test]
    fn zero_max_gauge_is_none() {
        let frame = TelemetryStreamResponse {
            actor: Some(actor(
                Gauge {
                    current: 10.0,
                    max: 0.0,
                },
                &[],
            )),
            ..Default::default()
        };
        let s = snapshot_from_frame(&frame);
        assert_eq!(s.health, None);
        assert_eq!(s.location, None, "empty hierarchy is no location");
    }

    #[test]
    fn blank_vehicle_name_is_none() {
        let mut v = vehicle();
        v.state.as_mut().unwrap().name.clear();
        let frame = TelemetryStreamResponse {
            vehicle: Some(v),
            ..Default::default()
        };
        let s = snapshot_from_frame(&frame);
        assert_eq!(s.vehicle_name, None);
        assert_eq!(s.speed_mps, Some(213.0));
    }

    #[test]
    fn status_mapping() {
        use ConnectionStatus as C;
        assert_eq!(map_status(&C::disconnected()), TelemetryStatus::Waiting);
        assert_eq!(
            map_status(&C::Disconnected {
                last_error: Some("refused".into())
            }),
            TelemetryStatus::Waiting
        );
        assert_eq!(map_status(&C::Connecting), TelemetryStatus::Waiting);
        assert_eq!(map_status(&C::Connected), TelemetryStatus::Connected);
        assert_eq!(map_status(&C::Stale), TelemetryStatus::Stale);
        assert_eq!(
            map_status(&C::Unauthenticated),
            TelemetryStatus::WrongPassphrase
        );
    }

    #[test]
    fn status_serializes_snake_case() {
        assert_eq!(
            serde_json::to_string(&TelemetryStatus::WrongPassphrase).unwrap(),
            "\"wrong_passphrase\""
        );
    }
}
