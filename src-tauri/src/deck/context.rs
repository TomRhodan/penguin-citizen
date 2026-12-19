//! Game context from a telemetry frame (where the player is, which seat, which
//! operator mode) and the page a layout shows for it.
//!
//! Behaviour modelled on RSI's StarDeck plugin (page switching by seat and
//! operator mode); this is an independent implementation.

use sc_telemetry_proto::v1::{
    ActorCrewRole, ActorLocomotionState, ActorOperatorMode, TelemetryStreamResponse, VehicleType,
};
use serde::{Deserialize, Serialize};

use super::layout::{ContextRule, Layout, Page};

/// Where the player is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Regime {
    /// No player, or a locomotion state this build does not know.
    #[default]
    Unknown,
    OnFoot,
    Eva,
    /// Seated in a vehicle within an atmosphere, or in any ground vehicle.
    VehicleAtmo,
    /// Seated in a vehicle outside any atmosphere.
    VehicleSpace,
}

/// Crew role of the occupied seat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Pilot,
    Gunner,
    Crew,
}

/// Operator mode of the occupied seat; `Inactive` when not seated or unknown.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OperatorMode {
    #[default]
    Inactive,
    Flight,
    Combat,
    Turret,
    Missile,
    Scanning,
    Mining,
    QuantumNavigation,
    Refuel,
    Salvage,
}

/// Everything page selection and deck tinting need from one frame.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct GameContext {
    pub regime: Regime,
    /// Set only while seated in a seat with a known role.
    pub role: Option<Role>,
    pub operator_mode: OperatorMode,
    /// `class_name` of the controlled vehicle, e.g. `RSI_Aurora_MR`.
    pub vehicle: Option<String>,
    /// The character's health pool is empty.
    pub dead: bool,
}

/// Derives the context from one frame. Stateless: a seated frame without
/// flight instruments counts as `VehicleAtmo`.
#[allow(dead_code)] // used from Task 6
pub fn context_from_frame(frame: &TelemetryStreamResponse) -> GameContext {
    let actor = frame.actor.as_ref();
    let dead = actor
        .and_then(|a| a.vitals.as_ref())
        .and_then(|v| v.health.as_ref())
        .is_some_and(|h| h.max > 0.0 && h.current <= 0.0);
    let vehicle_state = frame.vehicle.as_ref().and_then(|v| v.state.as_ref());
    let vehicle = vehicle_state
        .map(|v| v.class_name.trim())
        .filter(|name| !name.is_empty())
        .map(str::to_owned);

    let mut ctx = GameContext {
        vehicle,
        dead,
        ..GameContext::default()
    };
    let Some(state) = actor.and_then(|a| a.state.as_ref()) else {
        return ctx;
    };
    ctx.regime = match ActorLocomotionState::try_from(state.locomotion) {
        Ok(ActorLocomotionState::OnFoot) => Regime::OnFoot,
        Ok(ActorLocomotionState::Eva) => Regime::Eva,
        Ok(ActorLocomotionState::Seated) => {
            ctx.role = match ActorCrewRole::try_from(state.crew_role) {
                Ok(ActorCrewRole::Pilot) => Some(Role::Pilot),
                Ok(ActorCrewRole::Gunner) => Some(Role::Gunner),
                Ok(ActorCrewRole::Crew) => Some(Role::Crew),
                _ => None,
            };
            ctx.operator_mode = state
                .operator_mode
                .map_or(OperatorMode::Inactive, operator_mode_from_wire);
            seated_regime(vehicle_state)
        }
        _ => Regime::Unknown,
    };
    ctx
}

fn operator_mode_from_wire(value: i32) -> OperatorMode {
    match ActorOperatorMode::try_from(value) {
        Ok(ActorOperatorMode::Flight) => OperatorMode::Flight,
        Ok(ActorOperatorMode::Combat) => OperatorMode::Combat,
        Ok(ActorOperatorMode::Turret) => OperatorMode::Turret,
        Ok(ActorOperatorMode::Missile) => OperatorMode::Missile,
        Ok(ActorOperatorMode::Scanning) => OperatorMode::Scanning,
        Ok(ActorOperatorMode::Mining) => OperatorMode::Mining,
        Ok(ActorOperatorMode::QuantumNavigation) => OperatorMode::QuantumNavigation,
        Ok(ActorOperatorMode::Refuel) => OperatorMode::Refuel,
        Ok(ActorOperatorMode::Salvage) => OperatorMode::Salvage,
        _ => OperatorMode::Inactive,
    }
}

/// Ground vehicles always count as atmosphere. Otherwise the game reports an
/// altitude only inside an atmosphere.
fn seated_regime(vehicle: Option<&sc_telemetry_proto::v1::VehicleState>) -> Regime {
    let Some(vehicle) = vehicle else {
        return Regime::VehicleAtmo;
    };
    if matches!(
        VehicleType::try_from(vehicle.r#type),
        Ok(VehicleType::Ground | VehicleType::Gravlev | VehicleType::Boat)
    ) {
        return Regime::VehicleAtmo;
    }
    match vehicle.flight.as_ref().and_then(|f| f.instruments.as_ref()) {
        Some(instruments) if instruments.altitude.is_none() => Regime::VehicleSpace,
        _ => Regime::VehicleAtmo,
    }
}

/// Picks the page for `ctx`, or `None` to keep the current page.
///
/// `None` while the regime is unknown or the character is dead. Otherwise
/// pages for the current vehicle are tried first, then pages without a
/// vehicle. Within a tier the best-matching rule wins: a matched operator
/// mode outranks a matched role, which outranks a matched regime. Ties go to
/// the earlier page.
#[allow(dead_code)] // used from Task 6
pub fn resolve_page(ctx: &GameContext, layout: &Layout) -> Option<String> {
    if ctx.regime == Regime::Unknown || ctx.dead {
        return None;
    }
    let for_vehicle = |page: &&Page| match (&page.vehicle, &ctx.vehicle) {
        (Some(wanted), Some(current)) => wanted == current,
        _ => false,
    };
    let generic = |page: &&Page| page.vehicle.is_none();
    best_page(ctx, layout.pages.iter().filter(for_vehicle))
        .or_else(|| best_page(ctx, layout.pages.iter().filter(generic)))
        .map(|page| page.name.clone())
}

fn best_page<'a>(
    ctx: &GameContext,
    pages: impl Iterator<Item = &'a Page>,
) -> Option<&'a Page> {
    let mut best: Option<(Specificity, &Page)> = None;
    for page in pages {
        let Some(score) = page.contexts.iter().filter_map(|r| specificity(r, ctx)).max() else {
            continue;
        };
        if best.is_none_or(|(top, _)| score > top) {
            best = Some((score, page));
        }
    }
    best.map(|(_, page)| page)
}

/// (operator mode, role, regime) constrained by a matching rule; compared
/// lexicographically.
type Specificity = (bool, bool, bool);

fn specificity(rule: &ContextRule, ctx: &GameContext) -> Option<Specificity> {
    let regime = rule.regime.map(|r| r == ctx.regime);
    let role = rule.role.map(|r| Some(r) == ctx.role);
    let mode = rule.operator_mode.map(|m| m == ctx.operator_mode);
    if [regime, role, mode].contains(&Some(false)) {
        return None;
    }
    Some((mode.is_some(), role.is_some(), regime.is_some()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::deck::layout::default_layout;
    use sc_telemetry_proto::v1::{
        ActorFrame, ActorState, ActorVitals, Gauge, VehicleFlight, VehicleFlightInstruments,
        VehicleFrame, VehicleState,
    };

    fn seated(role: ActorCrewRole, mode: Option<ActorOperatorMode>) -> TelemetryStreamResponse {
        TelemetryStreamResponse {
            actor: Some(ActorFrame {
                state: Some(ActorState {
                    locomotion: ActorLocomotionState::Seated as i32,
                    crew_role: role as i32,
                    operator_mode: mode.map(|m| m as i32),
                    ..ActorState::default()
                }),
                ..ActorFrame::default()
            }),
            ..TelemetryStreamResponse::default()
        }
    }

    fn in_ship(
        mut frame: TelemetryStreamResponse,
        class: &str,
        altitude: Option<f32>,
    ) -> TelemetryStreamResponse {
        frame.vehicle = Some(VehicleFrame {
            state: Some(VehicleState {
                class_name: class.into(),
                r#type: VehicleType::Spaceship as i32,
                flight: Some(VehicleFlight {
                    instruments: Some(VehicleFlightInstruments {
                        altitude,
                        ..VehicleFlightInstruments::default()
                    }),
                    ..VehicleFlight::default()
                }),
                ..VehicleState::default()
            }),
        });
        frame
    }

    fn page_of(frame: &TelemetryStreamResponse) -> Option<String> {
        resolve_page(&context_from_frame(frame), &default_layout())
    }

    #[test]
    fn pilot_in_space_resolves_pilot() {
        let frame = in_ship(seated(ActorCrewRole::Pilot, None), "AEGS_Gladius", None);
        let ctx = context_from_frame(&frame);
        assert_eq!(ctx.regime, Regime::VehicleSpace);
        assert_eq!(ctx.role, Some(Role::Pilot));
        assert_eq!(ctx.vehicle.as_deref(), Some("AEGS_Gladius"));
        assert_eq!(page_of(&frame).as_deref(), Some("PILOT"));
        let atmo = in_ship(seated(ActorCrewRole::Pilot, None), "AEGS_Gladius", Some(900.0));
        assert_eq!(context_from_frame(&atmo).regime, Regime::VehicleAtmo);
        assert_eq!(page_of(&atmo).as_deref(), Some("PILOT"));
    }

    #[test]
    fn mining_operator_mode_resolves_mine() {
        let frame = in_ship(
            seated(ActorCrewRole::Pilot, Some(ActorOperatorMode::Mining)),
            "MISC_Prospector",
            Some(10.0),
        );
        assert_eq!(context_from_frame(&frame).operator_mode, OperatorMode::Mining);
        assert_eq!(page_of(&frame).as_deref(), Some("MINE"));
        let salvage = seated(ActorCrewRole::Crew, Some(ActorOperatorMode::Salvage));
        assert_eq!(page_of(&salvage).as_deref(), Some("SALV"));
        let scan = seated(ActorCrewRole::Pilot, Some(ActorOperatorMode::Scanning));
        assert_eq!(page_of(&scan).as_deref(), Some("SCAN"));
    }

    #[test]
    fn on_foot_resolves_self() {
        for locomotion in [ActorLocomotionState::OnFoot, ActorLocomotionState::Eva] {
            let frame = TelemetryStreamResponse {
                actor: Some(ActorFrame {
                    state: Some(ActorState {
                        locomotion: locomotion as i32,
                        ..ActorState::default()
                    }),
                    ..ActorFrame::default()
                }),
                ..TelemetryStreamResponse::default()
            };
            assert_eq!(page_of(&frame).as_deref(), Some("SELF"), "{locomotion:?}");
        }
    }

    #[test]
    fn gunner_seat_resolves_ship() {
        let frame = in_ship(seated(ActorCrewRole::Gunner, None), "RSI_Constellation", None);
        assert_eq!(context_from_frame(&frame).role, Some(Role::Gunner));
        assert_eq!(page_of(&frame).as_deref(), Some("SHIP"));
    }

    #[test]
    fn vehicle_specific_page_wins() {
        let mut layout = default_layout();
        let mut custom = layout.pages[0].clone();
        custom.name = "GLADIUS".into();
        custom.vehicle = Some("AEGS_Gladius".into());
        // Less specific than PILOT's rules, still wins for its vehicle.
        custom.contexts = vec![ContextRule {
            regime: Some(Regime::VehicleSpace),
            ..ContextRule::default()
        }];
        for block in &mut custom.blocks {
            block.id = format!("gladius.{}", block.id);
        }
        layout.pages.push(custom);

        let page = |class: &str, altitude| {
            let frame = in_ship(seated(ActorCrewRole::Pilot, None), class, altitude);
            resolve_page(&context_from_frame(&frame), &layout)
        };
        assert_eq!(page("AEGS_Gladius", None).as_deref(), Some("GLADIUS"));
        assert_eq!(page("AEGS_Sabre", None).as_deref(), Some("PILOT"));
        // The vehicle page's rule does not match in atmosphere: generic pages decide.
        assert_eq!(page("AEGS_Gladius", Some(500.0)).as_deref(), Some("PILOT"));
    }

    #[test]
    fn no_actor_resolves_none() {
        let frame = TelemetryStreamResponse::default();
        assert_eq!(context_from_frame(&frame), GameContext::default());
        assert_eq!(page_of(&frame), None);
    }

    #[test]
    fn dead_character_keeps_page() {
        let mut frame = in_ship(seated(ActorCrewRole::Pilot, None), "AEGS_Gladius", None);
        let vitals = |current| ActorVitals {
            health: Some(Gauge { current, max: 100.0 }),
            ..ActorVitals::default()
        };
        frame.actor.as_mut().unwrap().vitals = Some(vitals(0.0));
        let ctx = context_from_frame(&frame);
        assert!(ctx.dead);
        assert_eq!(resolve_page(&ctx, &default_layout()), None);
        frame.actor.as_mut().unwrap().vitals = Some(vitals(40.0));
        assert!(!context_from_frame(&frame).dead);
        // An unpopulated gauge (max 0) is no data, not death.
        frame.actor.as_mut().unwrap().vitals = Some(ActorVitals {
            health: Some(Gauge::default()),
            ..ActorVitals::default()
        });
        assert!(!context_from_frame(&frame).dead);
    }

    #[test]
    fn unknown_operator_mode_is_inactive() {
        let mut frame = seated(ActorCrewRole::Pilot, None);
        frame.actor.as_mut().unwrap().state.as_mut().unwrap().operator_mode = Some(10);
        assert_eq!(context_from_frame(&frame).operator_mode, OperatorMode::Inactive);
    }
}
