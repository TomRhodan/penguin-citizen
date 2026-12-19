//! The telemetry connection state as the settings page and the deck see it.

use sc_telemetry_client::stream::ConnectionStatus;
use serde::Serialize;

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
