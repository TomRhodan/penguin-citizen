//! The contract the player tracks, as the deck shows it.
//!
//! The game sends a contract's details only once per revision. The SDK keeps
//! them ([`ContractLatch`](sc_telemetry_client::ContractLatch)), so the deck
//! reads its `contract` channel and not the sampled frames.

use sc_telemetry_client::TrackedContract;
use sc_telemetry_proto::v1::ContractDetails;
use serde::Serialize;

/// The tracked contract. No tracked contract is `None` around this type.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ContractInfo {
    /// `None` until the first details arrive.
    pub details: Option<ContractView>,
    /// The game announced a newer revision; `details` are still the old ones.
    pub updating: bool,
}

/// Details of the contract. Texts the game left empty are `None`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ContractView {
    pub title: Option<String>,
    pub giver: Option<String>,
    pub objective: Option<String>,
    pub objectives_completed: u32,
    pub objectives_total: u32,
    /// When the contract times out (UTC, ms); `None` without a time limit.
    /// The page counts down by itself.
    pub ends_at_unix_ms: Option<i64>,
}

impl From<&TrackedContract> for ContractInfo {
    fn from(contract: &TrackedContract) -> Self {
        Self {
            details: contract.details.as_deref().map(ContractView::from),
            updating: contract.details.is_some() && contract.pending(),
        }
    }
}

impl From<&ContractDetails> for ContractView {
    fn from(details: &ContractDetails) -> Self {
        Self {
            title: text(&details.title),
            giver: text(&details.giver_name),
            objective: details
                .current_objective
                .as_ref()
                .and_then(|o| text(&o.text)),
            objectives_completed: details.objectives_completed.min(details.objectives_total),
            objectives_total: details.objectives_total,
            ends_at_unix_ms: details.ends_at_unix_ms,
        }
    }
}

fn text(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    use sc_telemetry_proto::v1::ContractObjective;

    fn tracked(
        revision: u32,
        details_revision: u32,
        details: Option<ContractDetails>,
    ) -> ContractInfo {
        ContractInfo::from(&TrackedContract {
            revision,
            details: details.map(Arc::new),
            details_revision,
        })
    }

    #[test]
    fn full_details_are_taken_over() {
        let info = tracked(
            3,
            3,
            Some(ContractDetails {
                title: "Cargo Haul".into(),
                giver_name: "Covalex".into(),
                current_objective: Some(ContractObjective {
                    text: "Deliver 3/5 boxes".into(),
                }),
                objectives_completed: 1,
                objectives_total: 4,
                ends_at_unix_ms: Some(1_800_000_000_000),
                ..ContractDetails::default()
            }),
        );
        assert!(!info.updating);
        assert_eq!(
            serde_json::to_value(info.details).unwrap(),
            serde_json::json!({
                "title": "Cargo Haul", "giver": "Covalex", "objective": "Deliver 3/5 boxes",
                "objectives_completed": 1, "objectives_total": 4, "ends_at_unix_ms": 1_800_000_000_000_i64,
            })
        );
    }

    #[test]
    fn empty_texts_and_missing_values_are_none() {
        let details = ContractDetails {
            title: "Bounty".into(),
            giver_name: " ".into(),
            current_objective: Some(ContractObjective::default()),
            objectives_completed: 5,
            objectives_total: 2,
            ..ContractDetails::default()
        };
        let view = tracked(1, 1, Some(details)).details.unwrap();
        assert_eq!(
            (view.giver, view.objective, view.ends_at_unix_ms),
            (None, None, None)
        );
        assert_eq!(
            (view.objectives_completed, view.objectives_total),
            (2, 2),
            "never more than all"
        );
    }

    #[test]
    fn details_can_be_missing_or_old() {
        let waiting = tracked(7, 0, None);
        assert_eq!((waiting.details, waiting.updating), (None, false));
        let old = tracked(8, 7, Some(ContractDetails::default()));
        assert!(old.updating && old.details.is_some());
    }
}
