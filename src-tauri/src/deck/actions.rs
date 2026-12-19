//! The single path from a deck button press to a Star Citizen `TriggerGameAction` call.
//!
//! Licence rules enforced here: one deliberate press sends exactly one call (no retries, no
//! macros, no repeat-while-held), a press id that was already seen is never sent again, and all
//! presses of all clients go through one FIFO with one call in flight at a time.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex as StdMutex};

use sc_telemetry_client::trigger_game_action;
use sc_telemetry_client::stream::Receivers;
use sc_telemetry_proto::v1::{TriggerGameActionStatus, TriggerableAction};
use serde::Serialize;
use tokio::sync::{watch, Mutex};

/// How many press ids are remembered per client for de-duplication.
const SEEN_PER_CLIENT: usize = 256;
/// Server-side bounds for `hold_ms`.
const HOLD_MIN_MS: u32 = 1;
const HOLD_MAX_MS: u32 = 10_000;

/// What happened to a press. Sent to the client as `snake_case`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PressStatus {
    /// The game fired the action.
    Ok,
    /// The action cannot run right now (the game's action map is inactive, or actions are off).
    NotAvailable,
    /// The game currently blocks the action (cutscene, menu, pilot incapacitated).
    Blocked,
    /// Triggered too recently, or a hold of this action is pending.
    RateLimited,
    /// The action is not on the game's allowlist.
    UnknownAction,
    /// The game refused a hold on a non-holdable action.
    NotHoldable,
    /// Actions are switched off in Penguin Citizen's deck settings; nothing was sent. (The game
    /// itself has no distinct status for "Game Telemetry Actions" being off: such a press maps
    /// to `NotAvailable` or `Error`.)
    ActionsDisabled,
    /// There is no live connection to the game.
    NoGame,
    /// This `(client, press_id)` was already seen; nothing was sent.
    Duplicate,
    /// The press waited too long behind other presses; it was dropped unsent, because the
    /// player has likely given up on it (a re-tap must not fire it twice).
    Expired,
    /// The call failed or the game reported a failure.
    Error,
}

impl From<TriggerGameActionStatus> for PressStatus {
    fn from(status: TriggerGameActionStatus) -> Self {
        match status {
            TriggerGameActionStatus::Ok => Self::Ok,
            TriggerGameActionStatus::UnknownAction => Self::UnknownAction,
            TriggerGameActionStatus::MapInactive => Self::NotAvailable,
            TriggerGameActionStatus::RateLimited => Self::RateLimited,
            TriggerGameActionStatus::Failed => Self::Error,
            TriggerGameActionStatus::HoldNotAllowed => Self::NotHoldable,
            TriggerGameActionStatus::Filtered => Self::Blocked,
            TriggerGameActionStatus::Unspecified => Self::Error,
        }
    }
}

/// One entry of the game's allowlist.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AllowedAction {
    pub name: String,
    pub category: String,
    pub holdable: bool,
}

/// Clamps a client's `hold_ms` to `1..=10000`, and drops it for non-holdable actions.
pub fn clamp_hold(hold_ms: Option<u32>, holdable: bool) -> Option<u32> {
    if !holdable {
        return None;
    }
    hold_ms.map(|ms| ms.clamp(HOLD_MIN_MS, HOLD_MAX_MS))
}

struct Inner {
    session: watch::Receiver<Option<Receivers>>,
    /// Press ids seen per client, oldest first. Plain mutex: never held across an await.
    seen: StdMutex<HashMap<String, VecDeque<String>>>,
    /// The global FIFO: tokio's mutex is fair, so waiters are served in arrival order.
    gate: Mutex<()>,
}

/// Serialises all presses into `TriggerGameAction` calls. Cheap to clone.
#[derive(Clone)]
pub struct ActionGateway {
    inner: Arc<Inner>,
}

impl ActionGateway {
    pub fn new(session: watch::Receiver<Option<Receivers>>) -> Self {
        Self {
            inner: Arc::new(Inner {
                session,
                seen: StdMutex::new(HashMap::new()),
                gate: Mutex::new(()),
            }),
        }
    }

    /// The current session's receivers, cloned out so no `borrow()` guard outlives this call.
    fn receivers(&self) -> Option<Receivers> {
        self.inner.session.borrow().clone()
    }

    /// Records the press id; returns `false` if it was already seen for this client.
    fn first_sight(&self, client_id: &str, press_id: &str) -> bool {
        let mut seen = self.inner.seen.lock().unwrap_or_else(|e| e.into_inner());
        let ids = seen.entry(client_id.to_owned()).or_default();
        if ids.iter().any(|id| id == press_id) {
            return false;
        }
        if ids.len() >= SEEN_PER_CLIENT {
            ids.pop_front();
        }
        ids.push_back(press_id.to_owned());
        true
    }

    /// Sends one press to the game. At most one call is made, never a retry. The press id is
    /// recorded on entry, so a re-send while the first copy is still queued is a `Duplicate`.
    #[cfg(test)]
    pub async fn press(
        &self,
        client_id: &str,
        press_id: &str,
        action: &str,
        hold_ms: Option<u32>,
    ) -> PressStatus {
        self.press_if(client_id, press_id, action, hold_ms, || None).await
    }

    /// Like [`press`](Self::press), but `refuse` is asked once this press has its turn,
    /// right before the game is called. `Some(status)` drops the press unsent with that
    /// status (e.g. the session ended, actions were switched off or the press is too old).
    pub async fn press_if(
        &self,
        client_id: &str,
        press_id: &str,
        action: &str,
        hold_ms: Option<u32>,
        refuse: impl FnOnce() -> Option<PressStatus>,
    ) -> PressStatus {
        if !self.first_sight(client_id, press_id) {
            log::info!("deck: duplicate press {press_id} from {client_id} ignored");
            return PressStatus::Duplicate;
        }
        let _turn = self.inner.gate.lock().await;
        if let Some(status) = refuse() {
            log::info!("deck: dropped queued press {press_id} of {client_id} unsent ({status:?})");
            return status;
        }

        // Read the session only after our turn, so it is the freshest one.
        let Some(receivers) = self.receivers() else {
            return PressStatus::NoGame;
        };
        let link = receivers.channel.borrow().clone();
        let Some(link) = link else {
            return PressStatus::NoGame;
        };
        let actions = receivers.actions.borrow().clone();
        let Some(entry) = actions
            .as_deref()
            .and_then(|list| list.iter().find(|a| a.action_name == action))
        else {
            return PressStatus::UnknownAction;
        };
        let hold = clamp_hold(hold_ms, entry.holdable);

        match trigger_game_action(&link, action, hold).await {
            Ok(status) => {
                log::info!("deck: press {action} (hold {hold:?}) -> {status:?}");
                status.into()
            }
            Err(e) => {
                log::warn!("deck: press {action} failed: {e}");
                PressStatus::Error
            }
        }
    }

    /// Takes the gateway's turn, so presses queue behind it (tests only).
    #[cfg(test)]
    pub(crate) async fn hold_turn(&self) -> tokio::sync::MutexGuard<'_, ()> {
        self.inner.gate.lock().await
    }

    /// The game's allowlist; empty while there is no session or the game offers none.
    #[cfg(test)]
    pub fn allowlist(&self) -> Vec<AllowedAction> {
        let Some(receivers) = self.receivers() else {
            return Vec::new();
        };
        let actions = receivers.actions.borrow().clone();
        actions.as_deref().map(allowed_from).unwrap_or_default()
    }
}

/// The deck's view of the game's allowlist.
pub fn allowed_from(list: &[TriggerableAction]) -> Vec<AllowedAction> {
    list.iter()
        .map(|a| AllowedAction {
            name: a.action_name.clone(),
            category: a.category.clone(),
            holdable: a.holdable,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use sc_telemetry_client::connect;
    use sc_telemetry_client::stream::channels;
    use sc_telemetry_mock::{ListActions, MockServer};
    use std::time::Duration;

    fn act(name: &str, holdable: bool) -> TriggerableAction {
        TriggerableAction {
            action_name: name.to_owned(),
            category: "test".to_owned(),
            holdable,
        }
    }

    /// A gateway wired to a live mock session offering `a` (tap) and `h` (holdable).
    async fn live(mock: &MockServer) -> ActionGateway {
        let (senders, receivers) = channels();
        let link = connect(&mock.addr().to_string(), None).await.expect("connect");
        senders
            .actions
            .send_replace(Some(Arc::from(vec![act("a", false), act("h", true)])));
        senders.channel.send_replace(Some(link));
        let (tx, rx) = watch::channel(Some(receivers));
        // keep the senders alive for the test's duration
        std::mem::forget((tx, senders));
        ActionGateway::new(rx)
    }

    async fn mock() -> MockServer {
        MockServer::builder()
            .list_actions(ListActions::Ok(vec![act("a", false), act("h", true)]))
            .start()
            .await
    }

    #[test]
    fn clamp_hold_rules() {
        assert_eq!(clamp_hold(None, true), None);
        assert_eq!(clamp_hold(Some(0), true), Some(1));
        assert_eq!(clamp_hold(Some(500), true), Some(500));
        assert_eq!(clamp_hold(Some(99_999), true), Some(10_000));
        assert_eq!(clamp_hold(Some(500), false), None);
    }

    #[test]
    fn status_mapping_is_one_to_one() {
        use TriggerGameActionStatus as S;
        assert_eq!(PressStatus::from(S::Ok), PressStatus::Ok);
        assert_eq!(PressStatus::from(S::UnknownAction), PressStatus::UnknownAction);
        assert_eq!(PressStatus::from(S::MapInactive), PressStatus::NotAvailable);
        assert_eq!(PressStatus::from(S::RateLimited), PressStatus::RateLimited);
        assert_eq!(PressStatus::from(S::Failed), PressStatus::Error);
        assert_eq!(PressStatus::from(S::HoldNotAllowed), PressStatus::NotHoldable);
        assert_eq!(PressStatus::from(S::Filtered), PressStatus::Blocked);
        assert_eq!(
            serde_json::to_string(&PressStatus::RateLimited).unwrap(),
            "\"rate_limited\""
        );
    }

    #[tokio::test]
    async fn press_reaches_game_exactly_once() {
        let mock = mock().await;
        let gw = live(&mock).await;
        assert_eq!(gw.press("c1", "p1", "a", None).await, PressStatus::Ok);
        let calls = mock.wait_for_trigger_calls(1, Duration::from_secs(2)).await;
        assert_eq!(calls, vec!["a"]);
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(mock.counters().trigger_calls.len(), 1);
    }

    #[tokio::test]
    async fn duplicate_press_id_is_not_resent() {
        let mock = mock().await;
        let gw = live(&mock).await;
        assert_eq!(gw.press("c1", "p1", "a", None).await, PressStatus::Ok);
        assert_eq!(gw.press("c1", "p1", "a", None).await, PressStatus::Duplicate);
        // same id from another client is a different press
        assert_eq!(gw.press("c2", "p1", "a", None).await, PressStatus::Ok);
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert_eq!(mock.counters().trigger_calls.len(), 2);
    }

    #[tokio::test]
    async fn dedupe_window_is_256_per_client() {
        let mock = mock().await;
        let gw = live(&mock).await;
        for i in 0..=SEEN_PER_CLIENT {
            assert!(gw.first_sight("c1", &format!("p{i}")));
        }
        // p0 was evicted, p1 is still remembered
        assert!(gw.first_sight("c1", "p0"));
        assert!(!gw.first_sight("c1", "p2"));
    }

    #[tokio::test]
    async fn unknown_action_is_not_sent() {
        let mock = mock().await;
        let gw = live(&mock).await;
        assert_eq!(gw.press("c1", "p1", "nope", None).await, PressStatus::UnknownAction);
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert!(mock.counters().trigger_calls.is_empty());
    }

    #[tokio::test]
    async fn hold_is_clamped_to_10000() {
        let mock = mock().await;
        let gw = live(&mock).await;
        assert_eq!(gw.press("c1", "p1", "h", Some(99_999)).await, PressStatus::Ok);
        assert_eq!(mock.counters().trigger_holds, vec![Some(10_000)]);
    }

    #[tokio::test]
    async fn hold_dropped_for_non_holdable() {
        let mock = mock().await;
        let gw = live(&mock).await;
        assert_eq!(gw.press("c1", "p1", "a", Some(500)).await, PressStatus::Ok);
        assert_eq!(mock.counters().trigger_holds, vec![None]);
    }

    #[tokio::test]
    async fn game_status_is_passed_through_without_retry() {
        let mock = MockServer::builder()
            .list_actions(ListActions::Ok(vec![act("a", false)]))
            .trigger_status(TriggerGameActionStatus::RateLimited)
            .start()
            .await;
        let gw = live(&mock).await;
        assert_eq!(gw.press("c1", "p1", "a", None).await, PressStatus::RateLimited);
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(mock.counters().trigger_calls.len(), 1);
    }

    #[tokio::test]
    async fn rpc_failure_is_error_without_retry() {
        let mock = MockServer::builder()
            .list_actions(ListActions::Ok(vec![act("a", false)]))
            .fail_trigger(tonic::Code::Internal, "boom")
            .start()
            .await;
        let gw = live(&mock).await;
        assert_eq!(gw.press("c1", "p1", "a", None).await, PressStatus::Error);
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(mock.counters().trigger_calls.len(), 1);
    }

    #[tokio::test]
    async fn no_session_returns_no_game() {
        let (_tx, rx) = watch::channel(None);
        let gw = ActionGateway::new(rx);
        assert_eq!(gw.press("c1", "p1", "a", None).await, PressStatus::NoGame);
        assert!(gw.allowlist().is_empty());
    }

    #[tokio::test]
    async fn session_without_link_returns_no_game() {
        let (_senders, receivers) = channels();
        let (_tx, rx) = watch::channel(Some(receivers));
        let gw = ActionGateway::new(rx);
        assert_eq!(gw.press("c1", "p1", "a", None).await, PressStatus::NoGame);
    }

    #[tokio::test]
    async fn press_if_refused_is_not_sent() {
        let mock = mock().await;
        let gw = live(&mock).await;
        assert_eq!(
            gw.press_if("c1", "p1", "a", None, || Some(PressStatus::Expired)).await,
            PressStatus::Expired
        );
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert!(mock.counters().trigger_calls.is_empty());
    }

    #[tokio::test]
    async fn concurrent_presses_are_serialised_in_order() {
        let mock = mock().await;
        let gw = live(&mock).await;
        let (g1, g2) = (gw.clone(), gw.clone());
        let t1 = tokio::spawn(async move { g1.press("c1", "p1", "a", None).await });
        // let the first reach the gate before the second starts
        tokio::time::sleep(Duration::from_millis(5)).await;
        let t2 = tokio::spawn(async move { g2.press("c2", "p1", "h", None).await });
        assert_eq!(t1.await.unwrap(), PressStatus::Ok);
        assert_eq!(t2.await.unwrap(), PressStatus::Ok);
        let calls = mock.wait_for_trigger_calls(2, Duration::from_secs(2)).await;
        assert_eq!(calls, vec!["a", "h"]);
    }

    #[tokio::test]
    async fn allowlist_reports_game_actions() {
        let mock = mock().await;
        let gw = live(&mock).await;
        let list = gw.allowlist();
        assert_eq!(list.len(), 2);
        assert!(list.iter().any(|a| a.name == "h" && a.holdable));
        assert!(list.iter().any(|a| a.name == "a" && !a.holdable));
    }
}
