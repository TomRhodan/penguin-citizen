//! Scripted telemetry for demo mode (feature `deck-demo`): a loop of about
//! three minutes that walks through the situations the deck has pages for, so
//! the demo deck shows plausible, changing values and switches pages on its own.
//!
//! Phases: on foot → pilot in atmosphere → pilot in space (combat, then quantum
//! navigation) → crew seat → mining → salvage → scanning → dead → (loop).
//! Every value is a pure function of the frame index, so the loop is
//! deterministic and toggles flip at fixed moments. Only the end times of the
//! tracked contracts are absolute; they start from the time given to
//! [`demo_frames`], so the short one has run out from the second round on.

use sc_telemetry_proto::v1::{
    vehicle_annunciator::AnnunciatorState, vehicle_door_state::DoorLockState,
    vehicle_door_state::DoorOpenState, ActorContract, ActorCrewRole, ActorEnvironment, ActorFrame,
    ActorLocation, ActorLocomotionState, ActorOperatorMode, ActorState, ActorVitals, Availability,
    ContractDetails, ContractObjective, GameFrame, GameState, Gauge, LocationName, QuantumTravelState, TelemetryStreamResponse,
    VehicleAnnunciator, VehicleComponentDeploymentState as Deploy, VehicleDoorState, VehicleFlight,
    VehicleFlightInstruments, VehicleFlightSettings, VehicleFlightState, VehicleFrame,
    VehicleMasterMode, VehicleMasterModeState, VehiclePowerState, VehicleQuantumTravel,
    VehicleShields, VehicleState, VehicleType, WeaponsFrame, WeaponsSettings,
};

/// One situation of the demo loop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// Walking around a landing zone.
    OnFoot,
    /// Piloting a fighter in atmosphere (altitude reported).
    PilotAtmo,
    /// Pilot in space, operator mode Combat.
    PilotCombat,
    /// Pilot in space, operator mode Quantum Navigation, spooling and jumping.
    PilotQuantum,
    /// Sitting in a crew seat (not the pilot).
    CrewSeat,
    /// Pilot of a mining ship, operator mode Mining.
    Mining,
    /// Pilot of a salvage ship, operator mode Salvage.
    Salvage,
    /// Pilot of an exploration ship, operator mode Scanning.
    Scanning,
    /// The character is dead (health 0).
    Dead,
}

/// The loop: each phase with its length in frames (100 ms each).
pub const SCRIPT: [(Phase, usize); 9] = [
    (Phase::OnFoot, 220),
    (Phase::PilotAtmo, 220),
    (Phase::PilotCombat, 170),
    (Phase::PilotQuantum, 170),
    (Phase::CrewSeat, 150),
    (Phase::Mining, 220),
    (Phase::Salvage, 210),
    (Phase::Scanning, 200),
    (Phase::Dead, 100),
];

/// The whole loop, frame by frame, starting at `start_unix_ms`.
pub fn demo_frames(start_unix_ms: i64) -> Vec<TelemetryStreamResponse> {
    let mut frames = Vec::new();
    for (phase, len) in SCRIPT {
        for i in 0..len {
            let n = frames.len();
            let mut frame = frame(phase, i, n);
            if let Some(state) = frame.actor.as_mut().and_then(|a| a.state.as_mut()) {
                state.tracked_contract = contract(phase, i, start_unix_ms);
            }
            frames.push(frame);
        }
    }
    frames
}

/// Frame `i` of `phase`; `n` is the index in the whole loop (drives slow drifts).
pub fn frame(phase: Phase, i: usize, n: usize) -> TelemetryStreamResponse {
    let seated = !matches!(phase, Phase::OnFoot | Phase::Dead);
    TelemetryStreamResponse {
        actor: Some(actor(phase, i, n)),
        vehicle: seated.then(|| vehicle(phase, i, n)),
        weapons: seated.then(|| weapons(i)),
        game: Some(GameFrame {
            state: GameState::InGame as i32,
            ..GameFrame::default()
        }),
        ..TelemetryStreamResponse::default()
    }
}

// ---------------------------------------------------------------------------
// Helpers

/// A smooth wave between `lo` and `hi` with a period of `period` frames.
#[allow(clippy::cast_precision_loss)] // small frame counts
fn wave(n: usize, period: usize, lo: f32, hi: f32) -> f32 {
    let phase = (n % period) as f32 / period as f32 * std::f32::consts::TAU;
    lo + (hi - lo) * (0.5 - 0.5 * phase.cos())
}

/// Linear ramp from `from` to `to` over `len` frames, clamped.
#[allow(clippy::cast_precision_loss)] // small frame counts
fn ramp(i: usize, len: usize, from: f32, to: f32) -> f32 {
    let t = (i as f32 / len as f32).min(1.0);
    from + (to - from) * t
}

/// `true` in every second block of `period` frames, starting with `false`.
fn flip(i: usize, period: usize) -> bool {
    (i / period) % 2 == 1
}

fn name(display: &str) -> LocationName {
    LocationName {
        id: display.to_lowercase().replace(' ', "_"),
        display_name: display.to_owned(),
    }
}

fn gauge(current: f32, max: f32) -> Option<Gauge> {
    Some(Gauge { current, max })
}

fn on(active: bool) -> Option<Availability> {
    Some(Availability {
        enabled: true,
        active,
    })
}

// ---------------------------------------------------------------------------
// Actor

fn actor(phase: Phase, i: usize, n: usize) -> ActorFrame {
    let (locomotion, role, seat, mode) = match phase {
        Phase::OnFoot | Phase::Dead => {
            (ActorLocomotionState::OnFoot, ActorCrewRole::Unspecified, "", None)
        }
        Phase::CrewSeat => (
            ActorLocomotionState::Seated,
            ActorCrewRole::Crew,
            "Engineering Seat",
            Some(ActorOperatorMode::Flight),
        ),
        _ => {
            let mode = match phase {
                Phase::PilotCombat => ActorOperatorMode::Combat,
                Phase::PilotQuantum => ActorOperatorMode::QuantumNavigation,
                Phase::Mining => ActorOperatorMode::Mining,
                Phase::Salvage => ActorOperatorMode::Salvage,
                Phase::Scanning => ActorOperatorMode::Scanning,
                _ => ActorOperatorMode::Flight,
            };
            (ActorLocomotionState::Seated, ActorCrewRole::Pilot, "Pilot Seat", Some(mode))
        }
    };
    let in_space = matches!(
        phase,
        Phase::PilotCombat
            | Phase::PilotQuantum
            | Phase::CrewSeat
            | Phase::Mining
            | Phase::Salvage
            | Phase::Scanning
    );
    let hierarchy = if in_space {
        vec![name("Stanton"), name("Hurston"), name("Aberdeen")]
    } else {
        vec![name("Stanton"), name("Hurston"), name("Lorville")]
    };
    let health = match phase {
        Phase::Dead => 0.0,
        Phase::PilotCombat => ramp(i, 170, 100.0, 78.0),
        _ => wave(n, 900, 92.0, 100.0),
    };
    let heart = match phase {
        Phase::Dead => 0.0,
        Phase::PilotCombat => wave(i, 60, 98.0, 128.0),
        Phase::OnFoot => wave(i, 80, 68.0, 84.0),
        _ => wave(i, 120, 72.0, 90.0),
    };
    let crime_stat = u32::from(phase == Phase::Salvage && i > 120);
    ActorFrame {
        state: Some(ActorState {
            locomotion: locomotion as i32,
            crew_role: role as i32,
            seat_name: seat.to_owned(),
            #[allow(clippy::cast_possible_wrap)] // a few thousand frames
            uec_balance: 1_284_350 + (n as i64 / 25) * 75,
            operator_mode: mode.map(|m| m as i32),
            location: Some(ActorLocation {
                hierarchy,
                jurisdiction: Some(name("Hurston Dynamics")),
                armistice_zone: phase == Phase::OnFoot && i < 120,
            }),
            crime_stat,
            player_name: "Demo Pilot".to_owned(),
            ..ActorState::default()
        }),
        vitals: Some(ActorVitals {
            health: gauge(health, 100.0),
            oxygen: gauge(wave(i, 140, 0.93, 1.0), 1.0),
            hunger: gauge(ramp(n, 1_800, 82.0, 64.0), 100.0),
            thirst: gauge(ramp(n, 1_800, 77.0, 51.0), 100.0),
            body_temperature: gauge(wave(n, 400, 36.6, 37.3), 40.0),
            heart_rate: heart,
            gravity: if in_space { wave(i, 200, 0.98, 1.02) } else { 0.94 },
            pressure: if in_space { 1.0 } else { wave(n, 600, 0.96, 0.99) },
            intoxication_level: 0,
        }),
        environment: Some(ActorEnvironment {
            external_temperature: if in_space { -263.4 } else { wave(n, 500, 24.0, 29.5) },
            ambient_radiation_rate: wave(n, 300, 0.004, 0.02),
            breathable_atmosphere: !in_space,
        }),
    }
}

// ---------------------------------------------------------------------------
// Tracked contract

const MINUTE_MS: i64 = 60_000;

/// The tracked contract in frame `i` of `phase`. Like the game it sends the
/// details in one frame per revision only. The phases cover what the page must
/// show: none, details still missing, a time limit, no limit, no giver, long
/// texts, an update whose details are late, and little time left.
fn contract(phase: Phase, i: usize, start_unix_ms: i64) -> Option<ActorContract> {
    let long_title = "Priority Haul: Refined Ore and Medical Supplies from Aberdeen to Lorville and Everus Harbor";
    let long_objective =
        "Collect the remaining cargo at the Aberdeen mining outpost, bring it to the freight \
        elevator in Lorville, and wait there until the dock workers have confirmed the delivery";
    // revision, frame that carries the details, title, giver, objective, done, total, end
    let (revision, details_at, title, giver, objective, done, total, ends_in) = match phase {
        Phase::OnFoot if i < 60 => return None,
        Phase::Dead => return None,
        Phase::OnFoot => (
            1,
            100,
            "Local Delivery",
            "Covalex Shipping",
            "Pick up 3 boxes in Lorville",
            0,
            3,
            Some(120),
        ),
        Phase::PilotAtmo => (
            2,
            0,
            "Local Delivery",
            "Covalex Shipping",
            "Deliver 1/3 boxes to Everus Harbor",
            1,
            3,
            Some(120),
        ),
        Phase::PilotCombat | Phase::PilotQuantum => (
            3,
            0,
            "Bounty: Known Offender",
            "Hurston Security",
            "Neutralize the target near Daymar",
            1,
            2,
            None,
        ),
        Phase::CrewSeat => (
            4,
            0,
            "Distress Call",
            "",
            "Reach the stranded ship",
            0,
            1,
            None,
        ),
        Phase::Mining => (
            5,
            0,
            long_title,
            "Hurston Dynamics",
            long_objective,
            2,
            12,
            Some(26 * 60),
        ),
        // the new objective comes late: the old details stay until then
        Phase::Salvage => (
            6,
            120,
            long_title,
            "Hurston Dynamics",
            "Return to Lorville",
            11,
            12,
            Some(26 * 60),
        ),
        // starts after 136 s of the loop: about a minute and a half left
        Phase::Scanning => (
            7,
            0,
            "Search and Rescue",
            "Crusader Security",
            "Find the missing crew",
            1,
            2,
            Some(4),
        ),
    };
    let details = ContractDetails {
        contract_id: format!("demo_{revision}"),
        title: title.to_owned(),
        giver_name: giver.to_owned(),
        current_objective: Some(ContractObjective {
            text: objective.to_owned(),
        }),
        objectives_completed: done,
        objectives_total: total,
        ends_at_unix_ms: ends_in.map(|minutes| start_unix_ms + minutes * MINUTE_MS),
    };
    // Combat and quantum share a revision: its details came at the start of combat.
    let sends = i == details_at && phase != Phase::PilotQuantum;
    Some(ActorContract {
        revision,
        details: sends.then_some(details),
    })
}

// ---------------------------------------------------------------------------
// Vehicle

fn ship(phase: Phase) -> (&'static str, &'static str, &'static str) {
    match phase {
        Phase::Mining => ("Prospector", "MISC_Prospector", "MISC"),
        Phase::Salvage => ("Vulture", "DRAK_Vulture", "Drake Interplanetary"),
        Phase::Scanning => ("Terrapin", "ANVL_Terrapin", "Anvil Aerospace"),
        Phase::CrewSeat => ("Cutlass Black", "DRAK_Cutlass_Black", "Drake Interplanetary"),
        _ => ("Gladius", "AEGS_Gladius", "Aegis Dynamics"),
    }
}

/// Gear: down while landed at the start of the atmosphere phase, then retracting.
fn gear(phase: Phase, i: usize) -> Deploy {
    match phase {
        Phase::PilotAtmo if i < 50 => Deploy::Deployed,
        Phase::PilotAtmo if i < 62 => Deploy::Retracting,
        Phase::PilotAtmo if i > 200 => Deploy::Deploying,
        Phase::Mining if (80..140).contains(&i) => Deploy::Deployed,
        _ => Deploy::Retracted,
    }
}

fn annunciators(phase: Phase, i: usize, shields: f32) -> VehicleAnnunciator {
    use AnnunciatorState as A;
    let mut a = VehicleAnnunciator {
        pwr: A::Nominal as i32,
        wpn: A::Nominal as i32,
        thr: A::Nominal as i32,
        shld: A::Nominal as i32,
        cool: A::Nominal as i32,
        qdrv: A::Nominal as i32,
        radr: A::Nominal as i32,
        prox: A::Off as i32,
        hit: A::Off as i32,
        misl: A::Off as i32,
    };
    if shields < 0.6 {
        a.shld = A::MinorOn as i32;
    }
    match phase {
        Phase::PilotCombat => {
            if (i / 25) % 3 == 1 {
                a.hit = A::MajorFlashing as i32;
            }
            if (60..100).contains(&i) {
                a.misl = A::MajorFlashing as i32;
            }
            a.wpn = A::MinorOn as i32;
        }
        Phase::PilotAtmo if i > 180 => a.prox = A::MinorFlashing as i32,
        Phase::Mining if flip(i, 45) => a.prox = A::MinorFlashing as i32,
        Phase::Salvage if (100..130).contains(&i) => a.hit = A::MinorFlashing as i32,
        Phase::Scanning => a.radr = A::MinorOn as i32,
        _ => {}
    }
    a
}

/// Per-face shield health in face order Front, Back, Left, Right. In combat
/// the left face is shot down while the overall level stays healthy; the crew
/// ship has a front/back layout (two faces).
fn shield_faces(phase: Phase, i: usize, level: f32) -> Vec<f32> {
    match phase {
        Phase::PilotCombat => vec![
            1.0 - wave(i, 110, 0.0, 0.5),
            0.95,
            1.0 - wave(i, 70, 0.0, 0.92),
            0.9 - wave(i, 130, 0.0, 0.3),
        ],
        Phase::CrewSeat => vec![level, (level - 0.05).max(0.0)],
        _ => vec![level; 4],
    }
}

/// The quantum drive: idle, aligning (spool rises), traveling (eta and
/// distance fall), cooldown. The state itself comes from `vehicle`.
fn quantum_travel(phase: Phase, i: usize, state: QuantumTravelState) -> VehicleQuantumTravel {
    let mut q = VehicleQuantumTravel {
        state: state as i32,
        ..VehicleQuantumTravel::default()
    };
    if phase != Phase::PilotQuantum {
        return q;
    }
    match state {
        QuantumTravelState::Aligning => {
            q.spool_ratio = ramp(i - 40, 49, 0.0, 1.0);
            q.calibration_ratio = ramp(i - 40, 49, 0.0, 1.0);
            q.destination = Some(name("Daymar"));
        }
        QuantumTravelState::Traveling => {
            q.spool_ratio = 1.0;
            q.calibration_ratio = 1.0;
            q.destination = Some(name("Daymar"));
            q.eta_seconds = Some(ramp(i - 90, 60, 48.0, 2.0));
            q.remaining_distance_m = Some(f64::from(ramp(i - 90, 60, 9.6e9, 3.0e8)));
        }
        _ => {}
    }
    q
}

fn vehicle(phase: Phase, i: usize, n: usize) -> VehicleFrame {
    let (name, class_name, manufacturer) = ship(phase);
    let atmo = phase == Phase::PilotAtmo;
    // m/s
    let speed = match phase {
        Phase::PilotAtmo if i < 50 => 0.0,
        Phase::PilotAtmo => ramp(i - 50, 120, 0.0, 210.0) + wave(i, 70, 0.0, 15.0),
        Phase::PilotCombat => wave(i, 90, 95.0, 235.0),
        Phase::PilotQuantum if (90..150).contains(&i) => 0.2 * 299_792_458.0, // 0.2 c
        Phase::PilotQuantum => wave(i, 100, 40.0, 120.0),
        Phase::Mining | Phase::Salvage => wave(i, 120, 0.0, 12.0),
        Phase::Scanning => wave(i, 150, 60.0, 180.0),
        _ => wave(i, 150, 110.0, 160.0),
    };
    let shields = match phase {
        Phase::PilotCombat => 1.0 - wave(i, 110, 0.0, 0.55),
        _ => wave(n, 700, 0.95, 1.0),
    };
    let qt_state = match phase {
        Phase::PilotQuantum if i < 40 => QuantumTravelState::Idle,
        Phase::PilotQuantum if i < 90 => QuantumTravelState::Aligning,
        Phase::PilotQuantum if i < 150 => QuantumTravelState::Traveling,
        Phase::PilotQuantum => QuantumTravelState::Cooldown,
        Phase::PilotCombat | Phase::Mining | Phase::Salvage => QuantumTravelState::Off,
        _ => QuantumTravelState::Idle,
    };
    let quantum_fuel = match phase {
        Phase::PilotQuantum if i >= 90 => ramp(i - 90, 60, 0.86, 0.61),
        Phase::PilotQuantum => 0.86,
        _ => wave(n, 1_000, 0.6, 0.9),
    };
    let master = if phase == Phase::PilotQuantum || (phase == Phase::Scanning && flip(i, 70)) {
        VehicleMasterMode::Navigation
    } else {
        VehicleMasterMode::Scm
    };
    VehicleFrame {
        state: Some(VehicleState {
            name: name.to_owned(),
            class_name: class_name.to_owned(),
            manufacturer: manufacturer.to_owned(),
            r#type: VehicleType::Spaceship as i32,
            lights_enabled: (atmo && i > 150) || phase == Phase::Salvage || flip(i, 90),
            doors: Some(VehicleDoorState {
                open_state: if phase == Phase::CrewSeat && flip(i, 50) {
                    DoorOpenState::Opened
                } else {
                    DoorOpenState::Closed
                } as i32,
                lock_state: if phase == Phase::CrewSeat && i < 30 {
                    DoorLockState::Unlocked
                } else {
                    DoorLockState::Locked
                } as i32,
            }),
            annunciators: Some(annunciators(phase, i, shields)),
            flight: Some(VehicleFlight {
                state: Some(VehicleFlightState {
                    is_landed: atmo && i < 50,
                    gear: Some(gear(phase, i) as i32),
                    vtol: Some(if atmo && (40..90).contains(&i) {
                        Deploy::Deployed
                    } else {
                        Deploy::Retracted
                    } as i32),
                    transformation: None,
                }),
                settings: Some(VehicleFlightSettings {
                    ifcs_coupled: on(!(phase == Phase::PilotCombat && flip(i, 40))),
                    ifcs_cruise_mode: on(phase == Phase::Scanning || (atmo && i > 120)),
                    ifcs_esp: on(true),
                    ifcs_g_safe: on(true),
                    ifcs_speed_limiter: on(true),
                    flight_light_amplification: flip(i + 30, 60),
                    ..VehicleFlightSettings::default()
                }),
                instruments: Some(VehicleFlightInstruments {
                    speed, // m/s; the deck shows km/h
                    hydrogen_fuel: ramp(n, 1_650, 0.97, 0.58),
                    quantum_fuel: Some(quantum_fuel),
                    altitude: atmo.then(|| 312.0 + ramp(i.saturating_sub(50), 170, 0.0, 2_400.0)),
                    radar_altitude: if atmo { ramp(i, 220, 0.0, 1_900.0) } else { 0.0 },
                    ..VehicleFlightInstruments::default()
                }),
            }),
            power: Some(VehiclePowerState {
                powerplants: true,
                engines: true,
                weapons: !(phase == Phase::CrewSeat && flip(i, 40)),
                coolers: true,
                life_support: true,
                gravity_generators: true,
                sensors: true,
                shield_generators: true,
                shield_emitters: true,
            }),
            shields: Some(VehicleShields {
                level: shields,
                faces: shield_faces(phase, i, shields),
            }),
            health: Some(match phase {
                Phase::PilotCombat => ramp(i, 170, 1.0, 0.82),
                Phase::Salvage => 0.74,
                _ => wave(n, 1_200, 0.9, 1.0),
            }),
            master_mode: Some(VehicleMasterModeState {
                mode: master as i32,
                spooled: true,
            }),
            quantum_travel: Some(quantum_travel(phase, i, qt_state)),
        }),
    }
}

fn weapons(i: usize) -> WeaponsFrame {
    WeaponsFrame {
        settings: Some(WeaponsSettings {
            gimbals_locked: flip(i, 55),
            staggered_fire: flip(i + 20, 80),
            ..WeaponsSettings::default()
        }),
        ..WeaponsFrame::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::deck::context::{context_from_frame, resolve_page};
    use crate::deck::fields::read_fields;
    use crate::deck::layout::{default_layout, effective_style, BlockStyle};
    use sc_field_catalog::NO_DATA;

    fn expected_page(phase: Phase) -> Option<&'static str> {
        match phase {
            Phase::OnFoot => Some("SELF"),
            Phase::PilotAtmo | Phase::PilotCombat | Phase::PilotQuantum => Some("PILOT"),
            Phase::CrewSeat => Some("SHIP"),
            Phase::Mining => Some("MINE"),
            Phase::Salvage => Some("SALV"),
            Phase::Scanning => Some("SCAN"),
            // the deck keeps the page it shows
            Phase::Dead => None,
        }
    }

    #[test]
    fn every_phase_resolves_to_its_page() {
        let layout = default_layout();
        for (phase, len) in SCRIPT {
            for i in [0, len / 2, len - 1] {
                let ctx = context_from_frame(&frame(phase, i, 0));
                assert_eq!(
                    resolve_page(&ctx, &layout).as_deref(),
                    expected_page(phase),
                    "{phase:?} frame {i}: {ctx:?}"
                );
                assert_eq!(ctx.dead, phase == Phase::Dead, "{phase:?}");
            }
        }
    }

    /// The page each phase shows has (nearly) all its fields filled.
    #[test]
    fn phase_pages_show_values() {
        let layout = default_layout();
        for (phase, len) in SCRIPT {
            let Some(page) = expected_page(phase) else { continue };
            let page = layout.pages.iter().find(|p| p.name == page).unwrap();
            let mut ids: Vec<&str> =
                page.blocks.iter().filter_map(|b| b.props.field.as_deref()).collect();
            // composites without an own `field`: their member fields count too
            for b in &page.blocks {
                if matches!(effective_style(b), BlockStyle::Tanks | BlockStyle::Lamps) {
                    ids.extend(b.props.fields.iter().map(String::as_str));
                }
            }
            let values = read_fields(&frame(phase, len / 2, 0), &ids);
            let empty: Vec<&str> = values
                .iter()
                .filter(|(_, v)| v.text == NO_DATA || v.text == "---")
                .map(|(id, _)| id.as_str())
                .collect();
            assert!(empty.len() * 10 <= ids.len(), "{phase:?} on {}: empty {empty:?}", page.name);
        }
    }

    fn phase_vehicles(phase: Phase) -> Vec<VehicleState> {
        let len = SCRIPT.iter().find(|(p, _)| *p == phase).unwrap().1;
        (0..len)
            .filter_map(|i| frame(phase, i, 0).vehicle.and_then(|v| v.state))
            .collect()
    }

    #[test]
    fn combat_has_four_faces_one_weak() {
        let mut weak = false;
        for v in phase_vehicles(Phase::PilotCombat) {
            let sh = v.shields.unwrap();
            assert_eq!(sh.faces.len(), 4);
            assert!(sh.faces.iter().all(|f| (0.0..=1.0).contains(f)));
            if sh.level >= 0.25 && sh.faces.iter().any(|f| *f < 0.25) {
                weak = true;
            }
        }
        assert!(weak, "no frame with a weak face and a healthy overall level");
    }

    #[test]
    fn quantum_phase_runs_aligning_then_traveling() {
        let qts: Vec<VehicleQuantumTravel> = phase_vehicles(Phase::PilotQuantum)
            .into_iter()
            .map(|v| v.quantum_travel.unwrap())
            .collect();
        let states: Vec<i32> = qts.iter().map(|q| q.state).collect();
        let mut order = states.clone();
        order.dedup();
        assert_eq!(
            order,
            [
                QuantumTravelState::Idle as i32,
                QuantumTravelState::Aligning as i32,
                QuantumTravelState::Traveling as i32,
                QuantumTravelState::Cooldown as i32,
            ]
        );
        let of = |s: QuantumTravelState| -> Vec<&VehicleQuantumTravel> {
            qts.iter().filter(|q| q.state == s as i32).collect()
        };
        let aligning = of(QuantumTravelState::Aligning);
        assert!(aligning.first().unwrap().spool_ratio < 0.1);
        assert!(aligning.last().unwrap().spool_ratio > 0.9);
        assert!(aligning.windows(2).all(|w| w[0].spool_ratio <= w[1].spool_ratio));
        assert!(aligning.iter().all(|q| q.destination.is_some()));
        let traveling = of(QuantumTravelState::Traveling);
        assert!(traveling.iter().all(|q| q.destination.is_some()));
        let eta: Vec<f32> = traveling.iter().map(|q| q.eta_seconds.unwrap()).collect();
        let dist: Vec<f64> = traveling.iter().map(|q| q.remaining_distance_m.unwrap()).collect();
        assert!(eta.windows(2).all(|w| w[0] > w[1]), "eta must fall");
        assert!(dist.windows(2).all(|w| w[0] > w[1]), "distance must fall");
        assert!(eta.last().unwrap() >= &0.0 && *dist.last().unwrap() >= 0.0);
    }

    /// Every case of the contract page shows up when the SDK's latch reads the loop.
    #[test]
    fn contracts_cover_every_case() {
        use crate::deck::contract::ContractInfo;
        let mut latch = sc_telemetry_client::ContractLatch::default();
        let start = 1_800_000_000_000;
        let (mut none, mut waiting, mut updating, mut no_limit, mut no_giver, mut low) = Default::default();
        for (n, frame) in demo_frames(start).iter().enumerate() {
            latch.absorb(frame);
            let info = latch.current().map(ContractInfo::from);
            let Some(info) = info else {
                none = true;
                continue;
            };
            updating |= info.updating;
            let Some(details) = info.details else {
                waiting = true;
                continue;
            };
            no_giver |= details.giver.is_none();
            no_limit |= details.ends_at_unix_ms.is_none();
            let now = start + i64::try_from(n).unwrap() * 100;
            low |= details.ends_at_unix_ms.is_some_and(|end| (1..=120_000).contains(&(end - now)));
        }
        assert_eq!([none, waiting, updating, no_limit, no_giver, low], [true; 6]);
    }

    #[test]
    fn an_annunciator_reaches_fault() {
        // `blocks.js` LAMPS: MAJOR_ON / MAJOR_FLASHING are the fault states.
        let ids = ["ann_pwr", "ann_wpn", "ann_thr", "ann_shld", "ann_cool", "ann_qdrv", "ann_radr", "ann_prox", "ann_hit", "ann_misl"];
        let hit = demo_frames(0).iter().any(|f| {
            let v = read_fields(f, &ids);
            ids.iter().any(|id| {
                v[*id].state.as_deref().is_some_and(|s| s == "MAJOR_ON" || s == "MAJOR_FLASHING")
            })
        });
        assert!(hit, "no annunciator ever reaches a major state");
    }

    #[test]
    fn loop_is_about_three_minutes_and_toggles_move() {
        let frames = demo_frames(0);
        let total: usize = SCRIPT.iter().map(|(_, len)| len).sum();
        assert_eq!(frames.len(), total);
        assert!((1_500..=1_900).contains(&total), "{total} frames");
        let ids = ["gear", "lights", "ifcs_coupled", "wpn_gimbal", "doors_open", "ann_hit", "qt_state"];
        let seen: Vec<_> = frames.iter().map(|f| read_fields(f, &ids)).collect();
        for id in ids {
            let mut states: Vec<&str> = seen.iter().filter_map(|v| v[id].state.as_deref()).collect();
            states.sort_unstable();
            states.dedup();
            assert!(states.len() >= 2, "{id} never changes: {states:?}");
        }
    }
}
