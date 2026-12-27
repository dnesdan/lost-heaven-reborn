//! Ported `ai_police_nastenka` police dispatch bulletin board (`Game.exe`) from `mafia-re`.
//!
//! Reference: `mafia-re` `game/ai/jp_ai_prislusnici.h` and `game/ai/jp_ai_prislusnici.cpp`,
//! plus `game/ai/jp_ai_main.h:512-513` (`~ai_police_nastenka`).
//! Pinned `Game.exe` base `0x400000`:
//! - `0x1388a0` (VA `0x5388a0`): `ai_police_nastenka::~ai_police_nastenka` -> [`PoliceBulletin::destroy`]
//! - `0x13bb50` (VA `0x53bb50`): `ai_police_nastenka::JaChcuCislo` -> [`PoliceBulletin::allocate_action_id`]
//! - `0x13bb60` (VA `0x53bb60`): `ai_police_nastenka::CoVlastneRobimPlukovniku` -> [`PoliceBulletin::find_action_for_officer`]
//! - `0x13bbf0` (VA `0x53bbf0`): `ai_police_nastenka::MamCisloDejAkci` -> [`PoliceBulletin::find_action_by_id`]
//! - `0x13bc50` (VA `0x53bc50`): `ai_police_nastenka::MamProVasAkciHosi` -> [`PoliceBulletin::dispatch_action`]
//! - `0x13c550` (VA `0x53c550`): `ai_police_nastenka::AkceDokoncenaPlukovniku` -> [`PoliceBulletin::finish_action`]
//! - `0x13c6f0` (VA `0x53c6f0`): `ai_police_nastenka::ZinvalidujAktora` -> [`PoliceBulletin::invalidate_actor`]
//! - `0x13c890` (VA `0x53c890`): `ai_police_nastenka::Tick` -> [`PoliceBulletin::tick`]
//! - `0x13c900` (VA `0x53c900`): `ai_police_nastenka::PlukovnikuMasVChladkuPlajeraFrafera` -> [`PoliceBulletin::is_player_caught`]
//! - `0x13c910` (VA `0x53c910`): `ai_police_nastenka::PlukovnikuRadsiHoSejmemNebudemSeSrat` -> [`PoliceBulletin::escalate_to_kill`]
//! - `0x13ca30` (VA `0x53ca30`): `ai_police_nastenka::PlukovnikuRadsiHoZatknemNebudemSeSrat` -> [`PoliceBulletin::escalate_to_arrest`]
//! - `0x13cb70` (VA `0x53cb70`): `ai_police_nastenka::MamHoZmrdaUzHoNechte` -> [`PoliceBulletin::claim_suspect_and_dismiss_others`]
//! - `0x13cbe0` (VA `0x53cbe0`): `ai_police_nastenka::PlukovnikuMamZmrdaPlayera` -> [`PoliceBulletin::mark_player_caught`]
//! - `0x13cbf0` (VA `0x53cbf0`): `ai_police_nastenka::PanoveZmenaZatkneteHoZmrda` -> [`PoliceBulletin::change_orders_to_arrest`]
//! - `0x13cc90` (VA `0x53cc90`): `ai_police_nastenka::PanoveZmenaZabijteHoZmrda` -> [`PoliceBulletin::change_orders_to_kill`]
//! - `0x13cd20` (VA `0x53cd20`): `ai_police_nastenka::PanoveKokotPremistujePrdel` -> [`PoliceBulletin::notify_suspect_vehicle_change`]
//! - `0x13d220` (VA `0x53d220`): `ai_police_nastenka::PanoveViditeZmrdaNeboSteTupci` -> [`PoliceBulletin::is_suspect_recognized`]
//! - `0x13d290` (VA `0x53d290`): `ai_police_nastenka::PanoveVytahneteBlokyAZapisteSiZmrda` -> [`PoliceBulletin::record_suspect_description`]
//! - `0x13d300` (VA `0x53d300`): `ai_police_nastenka::PanoveMateOciNaZmrdoviNeboCumitePoBabach` -> [`PoliceBulletin::is_suspect_recently_seen`]
//! - `0x13d3d0` (VA `0x53d3d0`): `ai_police_nastenka::PanoveJdeteNekdoPoZmrdovi` -> [`PoliceBulletin::is_suspect_pursued`]
//! - `0x13d420` (VA `0x53d420`): `ai_police_nastenka::PanoveJaUzHoVarovalZmetka` -> [`PoliceBulletin::broadcast_suspect_warned`]
//! - `0x13d480` (VA `0x53d480`): `ai_police_nastenka::PanoveHrajeteSiNaPoldy` -> [`PoliceBulletin::is_on_duty`]
//! - `0x13d490` (VA `0x53d490`): `ai_police_nastenka::MakamSefe` -> [`PoliceBulletin::set_on_duty`]
//! - `0x13d4a0` (VA `0x53d4a0`): `ai_police_nastenka::SemTrefenaLocklaKurva` -> [`PoliceBulletin::is_actor_in_police_action`]
//! - `0x13d530` (VA `0x53d530`): `ai_police_nastenka::VseckyUbozakyStopni` -> [`PoliceBulletin::freeze_bystanders`]
//! - `0x13d610` (VA `0x53d610`): `ai_police_nastenka::VseckyUbozakyRozejdi` -> [`PoliceBulletin::resume_bystanders`]
//! - `0x13d6e0` (VA `0x53d6e0`): `ai_police_nastenka::HosiPrkynkujete` -> [`PoliceBulletin::is_kicking_suspect_driver`]
//! - `0x13d740` (VA `0x53d740`): `ai_police_nastenka::TuMasZakaznika` -> [`PoliceBulletin::set_customer`]
//! - `0x13d750` (VA `0x53d750`): `ai_police_nastenka::KonecSmeny` -> [`PoliceBulletin::end_shift`]
//! - `0x13d7b0` (VA `0x53d7b0`): `ai_police_nastenka::ZastavMotorizovaneJednotky` -> [`PoliceBulletin::stop_motorized_units`]
//! - `0x13d8b0` (VA `0x53d8b0`): `ai_police_nastenka::SrackyPryc` -> [`PoliceBulletin::clear_anim_items`]
#![forbid(unsafe_code)]

use crate::frame_transform::FrameKey;
use crate::script_scheduler::ActorReferenceId;
use crate::sledovacka::{SLEDF_BOKOVKA, SLEDF_ROBERTEK, SLEDF_ZPET_NI_KROK};

// `ai_police_action::state` (`jp_ai_prislusnici.h:51-58`).
pub const POLICEACT_KILL_CAR: u32 = 0;
pub const POLICEACT_KILL_FOOT: u32 = 1;
pub const POLICEACT_FINE_CAR: u32 = 2;
pub const POLICEACT_FINE_FOOT: u32 = 3;
pub const POLICEACT_ARREST_CAR: u32 = 4;
pub const POLICEACT_ARREST_FOOT: u32 = 5;
pub const POLICEACT_BARRICADE: u32 = 6;
pub const POLICEACT_ENDED: u32 = 7;

// `ai_police_action::substate` (`jp_ai_prislusnici.h:61-62`).
pub const POLICEACT_SUB_CAR: u32 = 0;
pub const POLICEACT_SUB_FOOT: u32 = 1;

// `ai_police_action::flags` (`jp_ai_prislusnici.h:40-46`).
pub const POLICEACT_F_KICKING: u32 = 0x1;
pub const POLICEACT_F_RESTART: u32 = 0x2;
pub const POLICEACT_F_NO_CAR: u32 = 0x4;
pub const POLICEACT_F_ODD_SEAT_DOWN: u32 = 0x8;
pub const POLICEACT_F_EVEN_SEAT_UP: u32 = 0x10;
pub const POLICEACT_F_CHECK_ODD_SEAT: u32 = 0x20;
pub const POLICEACT_F_CHECK_EVEN_SEAT: u32 = 0x40;

// Native actor types referenced by `ai_police_nastenka` (`C_actor.h:19, 21, 46`).
pub const ACTOR_PLAYER: u32 = 2;
pub const ACTOR_CAR: u32 = 4;
pub const ACTOR_ENTITY: u32 = 0x1b;

// Native `C_actor::act_state` (`C_actor.h:66-68`).
pub const ACTSTATE_ACTIVE: u32 = 0;
pub const ACTSTATE_INACTIVE: u32 = 1;
pub const ACTSTATE_NONE: u32 = 2;

// Native `C_entity` constants (`jp_ai_entity.h:610-611, 1488, 1508, 1546-1562, 1659-1668`).
pub const POLICEACTION_MODE_ARREST: u32 = 0;
pub const POLICEACTION_MODE_FINE: u32 = 1;
pub const ENTITY_STATE_STOPPED: i32 = 10_000;
pub const ENTITY_FACTION_POLICE: u32 = 2;

pub const ENTITY_EVENT_POLICE_LEAVE: u32 = 0x0c;
pub const ENTITY_EVENT_POLICE_KILL: u32 = 0x0d;
pub const ENTITY_EVENT_POLICE_ARREST: u32 = 0x0e;
pub const ENTITY_EVENT_POLICE_GET_OUT: u32 = 0x0f;
pub const ENTITY_EVENT_POLICE_TO_CAR: u32 = 0x10;
pub const ENTITY_EVENT_POLICE_NOCAR: u32 = 0x11;
pub const ENTITY_EVENT_POLICE_CALL: u32 = 0x12;
pub const ENTITY_EVENT_POLICE_PATROL: u32 = 0x17;
pub const ENTITY_EVENT_POLICE_RELEASE: u32 = 0x18;

pub const ENTITY_SUB_POLICE_IDLE: u32 = 0;
pub const ENTITY_SUB_POLICE_BARRICADE: u32 = 1;
pub const ENTITY_SUB_POLICE_FIGHT: u32 = 2;
pub const ENTITY_SUB_POLICE_FIRE: u32 = 3;
pub const ENTITY_SUB_POLICE_TO_CAR: u32 = 4;
pub const ENTITY_SUB_POLICE_GET_OUT: u32 = 5;
pub const ENTITY_SUB_POLICE_IN_CAR: u32 = 6;
pub const ENTITY_SUB_POLICE_ACTION: u32 = 7;
pub const ENTITY_SUB_POLICE_RIDE: u32 = 8;
pub const ENTITY_SUB_POLICE_CALL: u32 = 9;

/// Maximum `player_caught_time` remaining once officers catch the player
/// (`POLICE_PLAYER_CAUGHT_TIME`, `jp_ai_prislusnici.cpp:1375`).
pub const POLICE_PLAYER_CAUGHT_TIME_MS: u32 = 12_000;

/// Initial `player_caught_time` written by `ZacatekSmeny` (`jp_ai_prislusnici.cpp:1037`).
pub const POLICE_SHIFT_START_CAUGHT_TIME_MS: u32 = 0x0fff_ffff;

/// Recent visual-contact window (ms) checked by vehicle-change and sight queries
/// (`jp_ai_prislusnici.cpp:1436, 1532`).
pub const POLICE_RECENT_SIGHT_WINDOW_MS: u32 = 2_000;

/// Shared sight query for this bulletin and the mission's AIManager board.
/// The live actor lookup can fail on a retired member. Visit members lazily
/// so a confirmed sighting ends the search before any later lookup.
/// mafia-re 2a0d9f5 game/ai/jp_ai_prislusnici.cpp:1522-1535.
pub(crate) fn try_recent_sighting<'a, E>(
    now: u32,
    suspect: ActorReferenceId,
    actions: impl Iterator<Item = (Option<ActorReferenceId>, &'a [ActorReferenceId])>,
    mut seen_time: impl FnMut(ActorReferenceId, ActorReferenceId) -> Result<Option<u32>, E>,
) -> Result<bool, E> {
    for (target, members) in actions {
        if target != Some(suspect) {
            continue;
        }
        for &member in members {
            if seen_time(member, suspect)?
                .is_some_and(|seen| now.wrapping_sub(seen) < POLICE_RECENT_SIGHT_WINDOW_MS)
            {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// Squared close-range line-of-sight threshold (`10.0 * 10.0` m^2) used by
/// `PanoveKokotPremistujePrdel` (`jp_ai_prislusnici.cpp:1442`).
pub const POLICE_CLOSE_SIGHT_DIST_SQ: f32 = 100.0;

/// Base delay (ms) before a `KILL_CAR` action triggers `SerSeMuDoCesty`
/// (`jp_ai_prislusnici.cpp:1112`).
pub const POLICE_BLOCK_WAY_BASE_MS: u32 = 60_000;

/// Random jitter bound (ms) added to `block_way_time` (`jp_ai_prislusnici.cpp:1112`).
pub const POLICE_BLOCK_WAY_RAND_MS: u32 = 15_000;

/// Suspect vehicle knowledge in `ai_police_action::suspect_car` (`jp_ai_prislusnici.h:99`).
///
/// Native code stores `(C_car *)-1` while the suspect has not been seen yet, `NULL`
/// when last seen on foot, or a concrete `C_car *` pointer when last seen in a vehicle.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum SuspectVehicle {
    /// Native `(C_car *)-1`: suspect not yet identified.
    #[default]
    Unknown,
    /// Native `NULL` (`None`) or a specific vehicle actor (`Some(car)`).
    Known(Option<ActorReferenceId>),
}

impl SuspectVehicle {
    /// Native pointer equality `car == action->suspect_car`: never matches `Unknown`.
    pub fn matches_car(self, car: Option<ActorReferenceId>) -> bool {
        self == Self::Known(car)
    }
}

/// One `ai_anim_item` entry managed by the `ai_animitem_manager` base (`jp_ai_prislusnici.h:19-25`).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct PoliceAnimItem {
    pub unknown_0: i32,
    pub unknown_4: i32,
    pub unknown_8: i32,
    pub frame: Option<FrameKey>,
}

/// One active police operation (`ai_police_action`, `jp_ai_prislusnici.h:67-117`).
#[derive(Clone, Debug, PartialEq)]
pub struct PoliceAction {
    pub last_pos: [f32; 3],
    pub last_dir: [f32; 3],
    pub members: Vec<ActorReferenceId>,
    pub last_pos_time: u32,
    pub state: u32,
    pub id: u32,
    pub substate: u32,
    pub block_way_time: u32,
    pub start_time: u32,
    pub last_seen: u32,
    pub seen_time: u32,
    pub next_call_time: u32,
    pub unusable_time: u32,
    pub flags: u32,
    pub seat_reset_time: u32,
    pub unknown_58: i32,
    pub car: Option<ActorReferenceId>,
    pub suspect: Option<ActorReferenceId>,
    pub suspect_car: SuspectVehicle,
    pub on_foot: bool,
}

impl Default for PoliceAction {
    fn default() -> Self {
        Self {
            last_pos: [0.0, 0.0, 0.0],
            last_dir: [1.0, 0.0, 0.0],
            members: Vec::new(),
            last_pos_time: 0,
            state: 0,
            id: 0,
            substate: 0,
            block_way_time: 0,
            start_time: 0,
            last_seen: 0,
            seen_time: 0,
            next_call_time: 0,
            unusable_time: 0,
            flags: 0,
            seat_reset_time: 0,
            unknown_58: 0,
            car: None,
            suspect: None,
            suspect_car: SuspectVehicle::Unknown,
            on_foot: false,
        }
    }
}

/// Parameters forwarded to `C_entity::SpawnPolice` (`jp_ai_prislusnici.cpp:1142-1233`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpawnPoliceRequest {
    pub officer: ActorReferenceId,
    pub suspect: ActorReferenceId,
    pub substate: u32,
    pub mode: u32,
    pub factor: f32,
    pub action_id: u32,
}

/// Parameters forwarded to `C_sledovacka::AddCarHunt` (`jp_ai_prislusnici.cpp:1146, 1173, 1201, 1334, 1357`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CarHuntRequest {
    pub car: ActorReferenceId,
    pub suspect: Option<ActorReferenceId>,
    pub flags: u32,
    pub hunt_time: u32,
    pub target_pos: [f32; 3],
    pub speed_factor: f32,
}

/// Result of `ai_sensors::Sniff` (`jp_ai_prislusnici.cpp:1475`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SniffObservation {
    pub pos: [f32; 3],
    pub dir: [f32; 3],
    pub time: u32,
}

/// Directive returned by [`PoliceBulletinHost::tick_action`] when a single
/// `ai_police_action::Tick` step asks the bulletin board to complete, end, or escalate.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ActionTickOutcome {
    #[default]
    Continue,
    /// Action finished (`AkceDokoncenaPlukovniku`).
    Finish,
    /// Action ended (`HosiKoncime(actor, except_actor)`).
    End {
        actor: Option<ActorReferenceId>,
        except_actor: bool,
    },
    /// Action escalated suspect to kill (`PlukovnikuRadsiHoSejmemNebudemSeSrat`).
    EscalateKill(ActorReferenceId),
    /// Action escalated suspect to arrest (`PlukovnikuRadsiHoZatknemNebudemSeSrat`).
    EscalateArrest(ActorReferenceId),
}

/// External world/mission/chase/entity hooks used by [`PoliceBulletin`].
pub trait PoliceBulletinHost {
    /// Current mission game time in milliseconds (`act_mission->GetGame()->GetGameTime()`).
    fn game_time(&self) -> u32;

    /// Uniform random integer in `0..bound` (`rnd(bound)`).
    fn random_u32(&mut self, bound: u32) -> u32;

    /// Native `C_actor::GetType()` (`ACTOR_*`), or `None` if unknown.
    fn actor_type(&self, actor: ActorReferenceId) -> Option<u32>;

    /// Native `C_human::GetCar()`, returning the vehicle actor the human occupies.
    fn human_car(&self, actor: ActorReferenceId) -> Option<ActorReferenceId>;

    /// Native `C_entity::GetFaction()` (`ENTITY_FACTION_*`), or `None` if not an entity.
    fn entity_faction(&self, actor: ActorReferenceId) -> Option<u32>;

    /// Native `C_entity::group_id`, if valid.
    fn entity_group_id(&self, actor: ActorReferenceId) -> Option<u32>;

    /// Whether `AIManager.groups.GetGroup(group_id)` is non-null.
    fn group_exists(&self, group_id: u32) -> bool;

    /// Native `AIManager.groups.NewGroup()`.
    fn create_group(&mut self) -> u32;

    /// Native `ai_group::Add(entity, role)`.
    fn add_entity_to_group(&mut self, group_id: u32, entity: ActorReferenceId, role: u32);

    /// Native `C_entity::SpawnPolice(suspect, substate, mode, factor, action_id)`.
    fn spawn_police(&mut self, request: SpawnPoliceRequest);

    /// Native `C_entity::Event(sender, event, data_actor)`.
    fn send_entity_event(
        &mut self,
        recipient: ActorReferenceId,
        sender: Option<ActorReferenceId>,
        event: u32,
        data_actor: Option<ActorReferenceId>,
    );

    /// Native `C_sledovacka::EnableChangeTables(enable)`.
    fn sledovacka_enable_change_tables(&mut self, enable: bool);

    /// Native `C_sledovacka::AddCarHunt(...)`.
    fn sledovacka_add_car_hunt(&mut self, request: CarHuntRequest);

    /// Native `C_sledovacka::RemoveCar(car)`.
    fn sledovacka_remove_car(&mut self, car: ActorReferenceId);

    /// Native `C_car::SetSiren(on)`.
    fn car_set_siren(&mut self, car: ActorReferenceId, on: bool);

    /// Native `C_actor::DelFrameForPossibleColl(car->GetFrame())`.
    fn car_del_frame_for_possible_coll(&mut self, car: ActorReferenceId);

    /// Native `car->GetFrame()->SetOn(on)`.
    fn car_set_frame_on(&mut self, car: ActorReferenceId, on: bool);

    /// Native `car->GetUpperCollOn()`.
    fn car_get_upper_coll_on(&self, car: ActorReferenceId) -> bool;

    /// Native `car->SetDynamicCollsOn(on, upper)`.
    fn car_set_dynamic_colls_on(&mut self, car: ActorReferenceId, on: bool, upper: bool);

    /// Native `car->Update(time)`.
    fn car_update(&mut self, car: ActorReferenceId, dt_ms: u32);

    /// Native `actor->SetActState(act_state)`.
    fn actor_set_act_state(&mut self, actor: ActorReferenceId, act_state: u32);

    /// Native `C_shvestky::ZalozSpisATahniDoRiti_Haleluja(suspect, suspect_car, on_foot)`.
    fn police_manager_archive_case(
        &mut self,
        suspect: ActorReferenceId,
        suspect_car: SuspectVehicle,
        on_foot: bool,
    );

    /// Native `C_shvestky::DamMuPokuritJesteVice(suspect, kill)`.
    fn police_manager_escalate_suspect(&mut self, suspect: ActorReferenceId, kill: bool);

    /// Native `entity->GetLogs()->GetLog(actor)->seen_time`, or `None` if no log entry exists.
    fn entity_character_log_seen_time(
        &self,
        entity: ActorReferenceId,
        target: ActorReferenceId,
    ) -> Option<u32>;

    /// Native `actor->GetFrame()->GetWorldPos()`.
    fn actor_world_pos(&self, actor: ActorReferenceId) -> Option<[f32; 3]>;

    /// Native `actor->GetFrame()->GetWorldDir()`.
    fn actor_world_dir(&self, actor: ActorReferenceId) -> Option<[f32; 3]>;

    /// Native `gifCollision.TestLineHStatic(pos, dir, NULL, NULL, 0)` (true if obstructed).
    fn test_line_h_static(&mut self, pos: [f32; 3], dir: [f32; 3]) -> bool;

    /// Native `entity->GetSensors()->Sniff(suspect, &pos, &dir, &time, NULL)`.
    fn entity_sniff(
        &mut self,
        entity: ActorReferenceId,
        suspect: ActorReferenceId,
    ) -> Option<SniffObservation>;

    /// Snapshot of `act_mission->GetActors()`.
    fn mission_actors(&self) -> Vec<ActorReferenceId>;

    /// Snapshot of `act_mission->GetGame()->GetActiveActors()`.
    fn active_actors(&self) -> Vec<ActorReferenceId>;

    /// Native `entity->ai_state += delta` (or `-= delta` via negative `delta`).
    fn adjust_entity_ai_state(&mut self, entity: ActorReferenceId, delta: i32);

    /// Native `act_mission->GetGame()->SetTrafficVisible(visible)`.
    fn set_traffic_visible(&mut self, visible: bool);

    /// Native `C_railway::salina_v_kine = paused`.
    fn set_railway_cutscene_paused(&mut self, paused: bool);

    /// Native `frame->LinkTo(NULL, 0)` in `ai_animitem_manager::Clear`.
    fn anim_item_unlink_frame(&mut self, frame: FrameKey);

    /// Native `frame->SetOn(false)` in `ai_animitem_manager::Clear`.
    fn anim_item_set_frame_on(&mut self, frame: FrameKey, on: bool);

    /// Native `frame->Release()` in `ai_animitem_manager::Clear`.
    fn anim_item_release_frame(&mut self, frame: FrameKey);

    /// Per-action step delegated from `ai_police_nastenka::Tick` to `ai_police_action::Tick`.
    fn tick_action(&mut self, _action: &mut PoliceAction, _dt_ms: u32) -> ActionTickOutcome {
        ActionTickOutcome::Continue
    }
}

/// Police dispatch bulletin board (`ai_police_nastenka`, `jp_ai_prislusnici.h:121-208`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PoliceBulletin {
    /// Base `ai_animitem_manager::items` (`+0x0`).
    items: Vec<PoliceAnimItem>,
    /// Active police actions (`+0x10`).
    actions: Vec<PoliceAction>,
    /// Next action number issued by `allocate_action_id` (`+0x20`).
    next_id: u32,
    /// Countdown (ms) until the player counts as caught (`+0x24`).
    player_caught_time: u32,
    /// Pursuit speed factor (`POLICE_SPEED_FACTOR`, `+0x28`).
    speed_factor: f32,
    /// Police on-duty flag (`+0x2c`).
    on_duty: u8,
    /// Optional taxi/police customer entity (`+0x30`).
    customer: Option<ActorReferenceId>,
}

fn finite_vec3(v: [f32; 3]) -> Option<[f32; 3]> {
    if v[0].is_finite() && v[1].is_finite() && v[2].is_finite() {
        Some(v)
    } else {
        None
    }
}

fn sanitize_factor(value: f32, fallback: f32) -> f32 {
    if value.is_finite() {
        value
    } else {
        fallback
    }
}

impl PoliceBulletin {
    /// Creates a zero-initialized bulletin matching the static global `AIManager.police`.
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a bulletin initialized to post-`ZacatekSmeny` shift-start defaults.
    pub fn for_shift_start() -> Self {
        Self {
            items: Vec::new(),
            actions: Vec::new(),
            next_id: 0,
            player_caught_time: POLICE_SHIFT_START_CAUGHT_TIME_MS,
            speed_factor: 1.0,
            on_duty: 0,
            customer: None,
        }
    }

    /// Resets the bulletin to shift-start state (`ZacatekSmeny`, `jp_ai_prislusnici.cpp:1033-1042`).
    pub fn start_shift(&mut self) {
        self.actions.clear();
        self.next_id = 0;
        self.player_caught_time = POLICE_SHIFT_START_CAUGHT_TIME_MS;
        self.on_duty = 0;
        self.speed_factor = 1.0;
        self.customer = None;
        self.items.clear();
    }

    pub fn actions(&self) -> &[PoliceAction] {
        &self.actions
    }

    pub fn actions_mut(&mut self) -> &mut Vec<PoliceAction> {
        &mut self.actions
    }

    pub fn items(&self) -> &[PoliceAnimItem] {
        &self.items
    }

    pub fn items_mut(&mut self) -> &mut Vec<PoliceAnimItem> {
        &mut self.items
    }

    pub fn next_id(&self) -> u32 {
        self.next_id
    }

    pub fn player_caught_time(&self) -> u32 {
        self.player_caught_time
    }

    pub fn set_player_caught_time(&mut self, ms: u32) {
        self.player_caught_time = ms;
    }

    pub fn speed_factor(&self) -> f32 {
        self.speed_factor
    }

    pub fn set_speed_factor(&mut self, factor: f32) {
        if factor.is_finite() {
            self.speed_factor = factor;
        }
    }

    pub fn customer(&self) -> Option<ActorReferenceId> {
        self.customer
    }

    /// Port of `Game.exe` RVA `0x1388a0` (VA `0x5388a0`, `ai_police_nastenka::~ai_police_nastenka`).
    ///
    /// Synthetic destructor (`jp_ai_main.h:512-513`): destroys the `actions` vector
    /// (freeing every action's `members` vector) and then the inherited `ai_animitem_manager::items`
    /// vector without unlinking or releasing borrowed frames.
    pub fn destroy(&mut self) -> (usize, usize) {
        let action_count = self.actions.len();
        for action in self.actions.drain(..) {
            drop(action.members);
        }
        self.actions.shrink_to_fit();
        let item_count = self.items.len();
        self.items.clear();
        self.items.shrink_to_fit();
        (action_count, item_count)
    }

    /// Port of `Game.exe` RVA `0x13bb50` (VA `0x53bb50`, `ai_police_nastenka::JaChcuCislo`).
    ///
    /// Allocates and returns the next action ID, incrementing `next_id`.
    pub fn allocate_action_id(&mut self) -> u32 {
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1);
        id
    }

    /// Port of `Game.exe` RVA `0x13bb60` (VA `0x53bb60`, `ai_police_nastenka::CoVlastneRobimPlukovniku`).
    ///
    /// Finds the first active police action containing `officer` in its `members` list.
    pub fn find_action_for_officer(&self, officer: ActorReferenceId) -> Option<&PoliceAction> {
        self.actions
            .iter()
            .find(|action| action.members.contains(&officer))
    }

    /// Port of `Game.exe` RVA `0x13bbf0` (VA `0x53bbf0`, `ai_police_nastenka::MamCisloDejAkci`).
    ///
    /// Finds the active police action with matching `id`.
    pub fn find_action_by_id(&self, id: u32) -> Option<&PoliceAction> {
        self.actions.iter().find(|action| action.id == id)
    }

    /// Port of `Game.exe` RVA `0x13bc50` (VA `0x53bc50`, `ai_police_nastenka::MamProVasAkciHosi`).
    ///
    /// Dispatches a group of officers onto a new police action (`POLICEACT_KILL_CAR`,
    /// `POLICEACT_FINE_CAR`, `POLICEACT_ARREST_CAR`, or `POLICEACT_BARRICADE`) against `suspect`.
    pub fn dispatch_action(
        &mut self,
        suspect: ActorReferenceId,
        mode: u32,
        officers: &[ActorReferenceId],
        known: bool,
        barricade_factor: f32,
        host: &mut impl PoliceBulletinHost,
    ) -> bool {
        let first_officer = match officers.first().copied() {
            Some(officer) if host.actor_type(officer) == Some(ACTOR_ENTITY) => officer,
            _ => return false,
        };

        let start_time = host.game_time();
        let (suspect_car, on_foot) = if known || self.is_suspect_recognized(suspect, host) {
            self.record_suspect_description(suspect, host);
            let current_car = host.human_car(suspect);
            (SuspectVehicle::Known(current_car), current_car.is_none())
        } else {
            (SuspectVehicle::Unknown, false)
        };

        let jitter = host.random_u32(POLICE_BLOCK_WAY_RAND_MS) % POLICE_BLOCK_WAY_RAND_MS;
        let block_way_time = jitter
            .wrapping_add(host.game_time())
            .wrapping_add(POLICE_BLOCK_WAY_BASE_MS);
        let id = self.allocate_action_id();

        let mut action = PoliceAction {
            last_pos: [0.0, 0.0, 0.0],
            last_dir: [1.0, 0.0, 0.0],
            members: officers.to_vec(),
            last_pos_time: 0,
            state: 0,
            id,
            substate: 0,
            block_way_time,
            start_time,
            last_seen: start_time,
            seen_time: 0,
            next_call_time: 0,
            unusable_time: 0,
            flags: 0,
            seat_reset_time: 0,
            unknown_58: 0,
            car: None,
            suspect: Some(suspect),
            suspect_car,
            on_foot,
        };

        // Join an existing AI group pursuing the same suspect if one exists; otherwise create one.
        let mut added_to_existing_group = false;
        for existing in &self.actions {
            if existing.suspect == Some(suspect) {
                if let Some(&leader) = existing.members.first() {
                    if let Some(group_id) = host.entity_group_id(leader) {
                        if host.group_exists(group_id) {
                            for &officer in officers {
                                host.add_entity_to_group(group_id, officer, 0);
                            }
                            added_to_existing_group = true;
                            break;
                        }
                    }
                }
            }
        }
        if !added_to_existing_group {
            let group_id = host.create_group();
            for &officer in officers {
                host.add_entity_to_group(group_id, officer, 0);
            }
        }

        let first_car = host.human_car(first_officer);
        let first_actor_car = first_car.filter(|&c| host.actor_type(c) == Some(ACTOR_CAR));
        let speed_factor = sanitize_factor(self.speed_factor, 1.0);

        match mode {
            POLICEACT_KILL_CAR => {
                if let Some(car) = first_actor_car {
                    action.car = Some(car);
                    action.state = POLICEACT_KILL_CAR;
                    for &member in &action.members {
                        if host.actor_type(member) == Some(ACTOR_ENTITY) {
                            host.spawn_police(SpawnPoliceRequest {
                                officer: member,
                                suspect,
                                substate: ENTITY_SUB_POLICE_FIRE,
                                mode: 0,
                                factor: 0.0,
                                action_id: action.id,
                            });
                        }
                    }
                    action.substate = POLICEACT_SUB_CAR;
                    host.sledovacka_enable_change_tables(true);
                    host.sledovacka_add_car_hunt(CarHuntRequest {
                        car,
                        suspect: Some(suspect),
                        flags: SLEDF_BOKOVKA,
                        hunt_time: 60,
                        target_pos: [0.0, 0.0, 0.0],
                        speed_factor,
                    });
                    host.car_set_siren(car, true);
                } else {
                    action.car = None;
                    action.state = POLICEACT_KILL_FOOT;
                    for &member in &action.members {
                        if host.actor_type(member) == Some(ACTOR_ENTITY) {
                            host.spawn_police(SpawnPoliceRequest {
                                officer: member,
                                suspect,
                                substate: ENTITY_SUB_POLICE_FIGHT,
                                mode: 0,
                                factor: 0.0,
                                action_id: action.id,
                            });
                        }
                    }
                    action.substate = POLICEACT_SUB_FOOT;
                }
                self.actions.push(action);
                true
            }
            POLICEACT_FINE_CAR => {
                if let Some(car) = first_actor_car {
                    action.car = Some(car);
                    action.state = POLICEACT_FINE_CAR;
                    for &member in &action.members {
                        if host.actor_type(member) == Some(ACTOR_ENTITY) {
                            host.spawn_police(SpawnPoliceRequest {
                                officer: member,
                                suspect,
                                substate: ENTITY_SUB_POLICE_IN_CAR,
                                mode: 0,
                                factor: 0.0,
                                action_id: action.id,
                            });
                        }
                    }
                    action.substate = POLICEACT_SUB_CAR;
                    host.sledovacka_enable_change_tables(true);
                    host.sledovacka_add_car_hunt(CarHuntRequest {
                        car,
                        suspect: Some(suspect),
                        flags: SLEDF_ZPET_NI_KROK,
                        hunt_time: 15,
                        target_pos: [0.0, 0.0, 0.0],
                        speed_factor,
                    });
                    host.car_set_siren(car, true);
                } else {
                    action.car = None;
                    action.state = POLICEACT_FINE_FOOT;
                    for &member in &action.members {
                        if host.actor_type(member) == Some(ACTOR_ENTITY) {
                            host.spawn_police(SpawnPoliceRequest {
                                officer: member,
                                suspect,
                                substate: ENTITY_SUB_POLICE_ACTION,
                                mode: POLICEACTION_MODE_FINE,
                                factor: 0.0,
                                action_id: action.id,
                            });
                        }
                    }
                    action.substate = POLICEACT_SUB_FOOT;
                }
                self.actions.push(action);
                true
            }
            POLICEACT_ARREST_CAR => {
                if let Some(car) = first_actor_car {
                    action.car = Some(car);
                    action.state = POLICEACT_ARREST_CAR;
                    for &member in &action.members {
                        if host.actor_type(member) == Some(ACTOR_ENTITY) {
                            host.spawn_police(SpawnPoliceRequest {
                                officer: member,
                                suspect,
                                substate: ENTITY_SUB_POLICE_IN_CAR,
                                mode: 0,
                                factor: 0.0,
                                action_id: action.id,
                            });
                        }
                    }
                    action.substate = POLICEACT_SUB_CAR;
                    host.sledovacka_enable_change_tables(true);
                    host.sledovacka_add_car_hunt(CarHuntRequest {
                        car,
                        suspect: Some(suspect),
                        flags: SLEDF_ROBERTEK,
                        hunt_time: 30,
                        target_pos: [0.0, 0.0, 0.0],
                        speed_factor,
                    });
                    host.car_set_siren(car, true);
                } else {
                    action.car = None;
                    action.state = POLICEACT_ARREST_FOOT;
                    for &member in &action.members {
                        if host.actor_type(member) == Some(ACTOR_ENTITY) {
                            host.spawn_police(SpawnPoliceRequest {
                                officer: member,
                                suspect,
                                substate: ENTITY_SUB_POLICE_ACTION,
                                mode: POLICEACTION_MODE_ARREST,
                                factor: 0.0,
                                action_id: action.id,
                            });
                        }
                    }
                    action.substate = POLICEACT_SUB_FOOT;
                }
                self.actions.push(action);
                true
            }
            POLICEACT_BARRICADE => {
                let factor = sanitize_factor(barricade_factor, 0.0);
                if first_car.is_some() {
                    return false;
                }
                let suspect_type = host.actor_type(suspect);
                if suspect_type != Some(ACTOR_PLAYER) && suspect_type != Some(ACTOR_ENTITY) {
                    return false;
                }
                for &member in &action.members {
                    if host.actor_type(member) == Some(ACTOR_ENTITY) {
                        host.spawn_police(SpawnPoliceRequest {
                            officer: member,
                            suspect,
                            substate: ENTITY_SUB_POLICE_BARRICADE,
                            mode: 0,
                            factor,
                            action_id: action.id,
                        });
                    }
                }
                action.state = POLICEACT_BARRICADE;
                self.actions.push(action);
                true
            }
            _ => false,
        }
    }

    /// Port of `Game.exe` RVA `0x13c550` (VA `0x53c550`, `ai_police_nastenka::AkceDokoncenaPlukovniku`).
    ///
    /// Completes and removes the police action with `action_id`, archiving its suspect dossier
    /// in the police manager (`C_shvestky::ZalozSpisATahniDoRiti_Haleluja`).
    pub fn finish_action(&mut self, action_id: u32, host: &mut impl PoliceBulletinHost) -> bool {
        let mut i = self.actions.len();
        while i > 0 {
            i -= 1;
            if self.actions[i].id == action_id {
                let action = self.actions.remove(i);
                if let Some(suspect) = action.suspect {
                    host.police_manager_archive_case(suspect, action.suspect_car, action.on_foot);
                }
                return true;
            }
        }
        false
    }

    /// Port of `Game.exe` RVA `0x13c6f0` (VA `0x53c6f0`, `ai_police_nastenka::ZinvalidujAktora`).
    ///
    /// Purges references to a destroyed or deactivated actor from `customer` and every active
    /// police action (as suspect, patrol car, or officer member).
    pub fn invalidate_actor(
        &mut self,
        actor: ActorReferenceId,
        host: &mut impl PoliceBulletinHost,
    ) {
        if self.customer == Some(actor) {
            self.customer = None;
        }
        let mut i = self.actions.len();
        while i > 0 {
            i -= 1;
            if i >= self.actions.len() {
                continue;
            }
            if self.actions[i].suspect == Some(actor) {
                self.end_action_at(i, None, false, host);
            } else if self.actions[i].car == Some(actor) {
                self.actions[i].car = None;
                match self.actions[i].state {
                    POLICEACT_KILL_CAR => {
                        self.actions[i].state = POLICEACT_KILL_FOOT;
                        self.actions[i].substate = POLICEACT_SUB_FOOT;
                    }
                    POLICEACT_FINE_CAR => {
                        self.actions[i].state = POLICEACT_FINE_FOOT;
                        self.actions[i].substate = POLICEACT_SUB_FOOT;
                    }
                    POLICEACT_ARREST_CAR => {
                        self.actions[i].state = POLICEACT_ARREST_FOOT;
                        self.actions[i].substate = POLICEACT_SUB_FOOT;
                    }
                    POLICEACT_ENDED => {
                        self.end_action_at(i, None, false, host);
                        return;
                    }
                    _ => {}
                }
            } else {
                let mut j = self.actions[i].members.len();
                while j > 0 {
                    j -= 1;
                    if self.actions[i].members[j] == actor {
                        self.actions[i].members.remove(j);
                        if !self.actions[i].members.is_empty() {
                            return;
                        }
                        let action_id = self.actions[i].id;
                        self.finish_action(action_id, host);
                        return;
                    }
                }
            }
        }
    }

    /// Port of `Game.exe` RVA `0x13c890` (VA `0x53c890`, `ai_police_nastenka::Tick`).
    ///
    /// Ticks every active action from back to front and decrements `player_caught_time`
    /// down to zero.
    pub fn tick(&mut self, dt_ms: u32, host: &mut impl PoliceBulletinHost) {
        let mut i = self.actions.len();
        while i > 0 {
            i -= 1;
            if i >= self.actions.len() {
                continue;
            }
            let outcome = host.tick_action(&mut self.actions[i], dt_ms);
            match outcome {
                ActionTickOutcome::Continue => {}
                ActionTickOutcome::Finish => {
                    let action_id = self.actions[i].id;
                    self.finish_action(action_id, host);
                }
                ActionTickOutcome::End {
                    actor,
                    except_actor,
                } => {
                    self.end_action_at(i, actor, except_actor, host);
                }
                ActionTickOutcome::EscalateKill(suspect) => {
                    self.escalate_to_kill(suspect, host);
                }
                ActionTickOutcome::EscalateArrest(suspect) => {
                    self.escalate_to_arrest(suspect, host);
                }
            }
        }
        self.player_caught_time = self.player_caught_time.saturating_sub(dt_ms);
    }

    /// Port of `Game.exe` RVA `0x13c900` (VA `0x53c900`, `ai_police_nastenka::PlukovnikuMasVChladkuPlajeraFrafera`).
    ///
    /// Returns `true` when the player-caught countdown has reached zero.
    pub fn is_player_caught(&self) -> bool {
        self.player_caught_time == 0
    }

    /// Port of `Game.exe` RVA `0x13c910` (VA `0x53c910`, `ai_police_nastenka::PlukovnikuRadsiHoSejmemNebudemSeSrat`).
    ///
    /// Escalates all non-barricade actions targeting `suspect` to lethal force, switches
    /// active motorized chases to `SLEDF_BOKOVKA`, and notifies `C_shvestky::DamMuPokuritJesteVice(..., true)`.
    pub fn escalate_to_kill(
        &mut self,
        suspect: ActorReferenceId,
        host: &mut impl PoliceBulletinHost,
    ) {
        let speed_factor = sanitize_factor(self.speed_factor, 1.0);
        for action in &mut self.actions {
            if action.suspect == Some(suspect) && action.state != POLICEACT_BARRICADE {
                broadcast_event(&action.members, None, ENTITY_EVENT_POLICE_KILL, None, host);
                if action.car.is_some() {
                    action.state = POLICEACT_KILL_CAR;
                } else {
                    action.state = POLICEACT_KILL_FOOT;
                }
                if action.substate == POLICEACT_SUB_CAR {
                    if let Some(car) = action.car {
                        host.sledovacka_enable_change_tables(false);
                        host.sledovacka_remove_car(car);
                        host.sledovacka_add_car_hunt(CarHuntRequest {
                            car,
                            suspect: action.suspect,
                            flags: SLEDF_BOKOVKA,
                            hunt_time: 60,
                            target_pos: [0.0, 0.0, 0.0],
                            speed_factor,
                        });
                    }
                }
            }
        }
        host.police_manager_escalate_suspect(suspect, true);
    }

    /// Port of `Game.exe` RVA `0x13ca30` (VA `0x53ca30`, `ai_police_nastenka::PlukovnikuRadsiHoZatknemNebudemSeSrat`).
    ///
    /// Escalates all non-kill, non-barricade actions targeting `suspect` to arrest, switches
    /// active motorized chases to `SLEDF_ROBERTEK`, and notifies `C_shvestky::DamMuPokuritJesteVice(..., false)`.
    pub fn escalate_to_arrest(
        &mut self,
        suspect: ActorReferenceId,
        host: &mut impl PoliceBulletinHost,
    ) {
        let speed_factor = sanitize_factor(self.speed_factor, 1.0);
        for action in &mut self.actions {
            if action.suspect == Some(suspect)
                && action.state != POLICEACT_KILL_CAR
                && action.state != POLICEACT_KILL_FOOT
                && action.state != POLICEACT_BARRICADE
            {
                broadcast_event(
                    &action.members,
                    None,
                    ENTITY_EVENT_POLICE_ARREST,
                    None,
                    host,
                );
                if action.car.is_some() {
                    action.state = POLICEACT_ARREST_CAR;
                } else {
                    action.state = POLICEACT_ARREST_FOOT;
                }
                if action.substate == POLICEACT_SUB_CAR {
                    if let Some(car) = action.car {
                        host.sledovacka_enable_change_tables(false);
                        host.sledovacka_remove_car(car);
                        host.sledovacka_add_car_hunt(CarHuntRequest {
                            car,
                            suspect: action.suspect,
                            flags: SLEDF_ROBERTEK,
                            hunt_time: 30,
                            target_pos: [0.0, 0.0, 0.0],
                            speed_factor,
                        });
                    }
                }
            }
        }
        host.police_manager_escalate_suspect(suspect, false);
    }

    /// Port of `Game.exe` RVA `0x13cb70` (VA `0x53cb70`, `ai_police_nastenka::MamHoZmrdaUzHoNechte`).
    ///
    /// Ends every action pursuing `suspect`, dismissing all officers except `officer`.
    pub fn claim_suspect_and_dismiss_others(
        &mut self,
        suspect: ActorReferenceId,
        officer: ActorReferenceId,
        host: &mut impl PoliceBulletinHost,
    ) {
        let mut i = self.actions.len();
        while i > 0 {
            i -= 1;
            if i < self.actions.len() && self.actions[i].suspect == Some(suspect) {
                self.end_action_at(i, Some(officer), true, host);
            }
        }
    }

    /// Port of `Game.exe` RVA `0x13cbe0` (VA `0x53cbe0`, `ai_police_nastenka::PlukovnikuMamZmrdaPlayera`).
    ///
    /// Caps `player_caught_time` at [`POLICE_PLAYER_CAUGHT_TIME_MS`] (`12_000` ms).
    pub fn mark_player_caught(&mut self) {
        if self.player_caught_time > POLICE_PLAYER_CAUGHT_TIME_MS {
            self.player_caught_time = POLICE_PLAYER_CAUGHT_TIME_MS;
        }
    }

    /// Port of `Game.exe` RVA `0x13cbf0` (VA `0x53cbf0`, `ai_police_nastenka::PanoveZmenaZatkneteHoZmrda`).
    ///
    /// Switches all non-kill actions targeting `suspect` to arrest mode and resets their sight timers.
    pub fn change_orders_to_arrest(
        &mut self,
        suspect: ActorReferenceId,
        host: &mut impl PoliceBulletinHost,
    ) {
        for action in &mut self.actions {
            if action.suspect == Some(suspect)
                && action.state != POLICEACT_KILL_CAR
                && action.state != POLICEACT_KILL_FOOT
            {
                broadcast_event(
                    &action.members,
                    None,
                    ENTITY_EVENT_POLICE_ARREST,
                    None,
                    host,
                );
                if action.car.is_some() {
                    action.state = POLICEACT_ARREST_CAR;
                } else {
                    action.state = POLICEACT_ARREST_FOOT;
                }
                action.last_seen = host.game_time();
                action.seen_time = 0;
            }
        }
    }

    /// Port of `Game.exe` RVA `0x13cc90` (VA `0x53cc90`, `ai_police_nastenka::PanoveZmenaZabijteHoZmrda`).
    ///
    /// Switches all non-barricade actions targeting `suspect` to kill mode and resets their sight timers.
    pub fn change_orders_to_kill(
        &mut self,
        suspect: ActorReferenceId,
        host: &mut impl PoliceBulletinHost,
    ) {
        for action in &mut self.actions {
            if action.suspect == Some(suspect) && action.state != POLICEACT_BARRICADE {
                broadcast_event(&action.members, None, ENTITY_EVENT_POLICE_KILL, None, host);
                if action.car.is_some() {
                    action.state = POLICEACT_KILL_CAR;
                } else {
                    action.state = POLICEACT_KILL_FOOT;
                }
                action.last_seen = host.game_time();
                action.seen_time = 0;
            }
        }
    }

    /// Port of `Game.exe` RVA `0x13cd20` (VA `0x53cd20`, `ai_police_nastenka::PanoveKokotPremistujePrdel`).
    ///
    /// Handles a suspect entering (`exited_car = None`) or exiting (`exited_car = Some(car)`) a vehicle.
    /// When witnessed (or `force` is `true`), updates every pursuing action's known vehicle and marks
    /// `on_foot = true`; otherwise records last-known position/direction via car tracking or officer sensors.
    pub fn notify_suspect_vehicle_change(
        &mut self,
        suspect: ActorReferenceId,
        exited_car: Option<ActorReferenceId>,
        force: bool,
        host: &mut impl PoliceBulletinHost,
    ) {
        let mut witnessed = false;
        'scan: for action in &self.actions {
            if action.suspect != Some(suspect) {
                continue;
            }
            if force {
                witnessed = true;
                break;
            }
            for &member in &action.members {
                if host.actor_type(member) != Some(ACTOR_ENTITY) {
                    continue;
                }
                let log_seen_time = match host.entity_character_log_seen_time(member, suspect) {
                    Some(t) => t,
                    None => continue,
                };
                let seen =
                    log_seen_time.saturating_add(POLICE_RECENT_SIGHT_WINDOW_MS) > host.game_time();
                let mut close = false;
                if let (Some(member_pos), Some(suspect_pos)) = (
                    host.actor_world_pos(member).and_then(finite_vec3),
                    host.actor_world_pos(suspect).and_then(finite_vec3),
                ) {
                    let dir = [
                        suspect_pos[0] - member_pos[0],
                        suspect_pos[1] - member_pos[1],
                        suspect_pos[2] - member_pos[2],
                    ];
                    if finite_vec3(dir).is_some() && !host.test_line_h_static(member_pos, dir) {
                        let dist_sq = dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2];
                        if dist_sq.is_finite() && dist_sq < POLICE_CLOSE_SIGHT_DIST_SQ {
                            close = true;
                        }
                    }
                }
                if seen || close {
                    if action.suspect_car.matches_car(exited_car) {
                        witnessed = true;
                        break 'scan;
                    }
                    if host.human_car(suspect).is_none() && action.on_foot {
                        witnessed = true;
                        break 'scan;
                    }
                }
            }
        }

        if witnessed {
            for action in &mut self.actions {
                if action.suspect == Some(suspect) {
                    action.suspect_car = SuspectVehicle::Known(host.human_car(suspect));
                    action.on_foot = true;
                }
            }
            return;
        }

        for action in &mut self.actions {
            if action.suspect != Some(suspect) {
                continue;
            }
            action.last_pos_time = 0;
            let in_car_chase = matches!(
                action.state,
                POLICEACT_KILL_CAR | POLICEACT_FINE_CAR | POLICEACT_ARREST_CAR
            ) && action.substate == POLICEACT_SUB_CAR;

            if in_car_chase {
                if let Some(pos) = host.actor_world_pos(suspect).and_then(finite_vec3) {
                    action.last_pos = pos;
                }
                if let Some(dir) = host.actor_world_dir(suspect).and_then(finite_vec3) {
                    action.last_dir = dir;
                }
                action.last_pos_time = host.game_time();
            } else {
                for &member in &action.members {
                    if host.actor_type(member) != Some(ACTOR_ENTITY) {
                        continue;
                    }
                    if let Some(sniff) = host.entity_sniff(member, suspect) {
                        if sniff.time > action.last_pos_time {
                            if let Some(pos) = finite_vec3(sniff.pos) {
                                action.last_pos = pos;
                            }
                            if let Some(dir) = finite_vec3(sniff.dir) {
                                action.last_dir = dir;
                            }
                            action.last_pos_time = sniff.time;
                        }
                    }
                }
            }
        }
    }

    /// Port of `Game.exe` RVA `0x13d220` (VA `0x53d220`, `ai_police_nastenka::PanoveViditeZmrdaNeboSteTupci`).
    ///
    /// Returns `true` if any active action targeting `suspect` recognizes their current
    /// vehicle (or recognizes them on foot).
    pub fn is_suspect_recognized(
        &self,
        suspect: ActorReferenceId,
        host: &impl PoliceBulletinHost,
    ) -> bool {
        for action in &self.actions {
            if action.suspect == Some(suspect) {
                let car = host.human_car(suspect);
                if action.suspect_car.matches_car(car) {
                    return true;
                }
                if car.is_none() && action.on_foot {
                    return true;
                }
            }
        }
        false
    }

    /// Port of `Game.exe` RVA `0x13d290` (VA `0x53d290`, `ai_police_nastenka::PanoveVytahneteBlokyAZapisteSiZmrda`).
    ///
    /// Writes down `suspect`'s current vehicle across all actions targeting them, setting
    /// `on_foot = true` when they are currently outside a vehicle.
    pub fn record_suspect_description(
        &mut self,
        suspect: ActorReferenceId,
        host: &impl PoliceBulletinHost,
    ) {
        for action in &mut self.actions {
            if action.suspect == Some(suspect) {
                let car = host.human_car(suspect);
                action.suspect_car = SuspectVehicle::Known(car);
                if car.is_none() {
                    action.on_foot = true;
                }
            }
        }
    }

    /// Port of `Game.exe` RVA `0x13d300` (VA `0x53d300`, `ai_police_nastenka::PanoveMateOciNaZmrdoviNeboCumitePoBabach`).
    ///
    /// Returns `true` if any officer pursuing `suspect` logged visual contact within the last 2000 ms.
    pub fn is_suspect_recently_seen(
        &self,
        suspect: ActorReferenceId,
        host: &impl PoliceBulletinHost,
    ) -> bool {
        try_recent_sighting::<std::convert::Infallible>(
            host.game_time(),
            suspect,
            self.actions
                .iter()
                .map(|a| (a.suspect, a.members.as_slice())),
            |member, target| Ok(host.entity_character_log_seen_time(member, target)),
        )
        .unwrap_or_else(|never| match never {})
    }

    /// Port of `Game.exe` RVA `0x13d3d0` (VA `0x53d3d0`, `ai_police_nastenka::PanoveJdeteNekdoPoZmrdovi`).
    ///
    /// Returns `true` if at least one active police action targets `suspect`.
    pub fn is_suspect_pursued(&self, suspect: ActorReferenceId) -> bool {
        self.actions
            .iter()
            .any(|action| action.suspect == Some(suspect))
    }

    /// Port of `Game.exe` RVA `0x13d420` (VA `0x53d420`, `ai_police_nastenka::PanoveJaUzHoVarovalZmetka`).
    ///
    /// Broadcasts `ENTITY_EVENT_POLICE_PATROL` from `officer` about `suspect` to all other
    /// members in every action pursuing `suspect`.
    pub fn broadcast_suspect_warned(
        &self,
        suspect: ActorReferenceId,
        officer: ActorReferenceId,
        host: &mut impl PoliceBulletinHost,
    ) {
        for action in &self.actions {
            if action.suspect == Some(suspect) {
                broadcast_event(
                    &action.members,
                    Some(officer),
                    ENTITY_EVENT_POLICE_PATROL,
                    Some(suspect),
                    host,
                );
            }
        }
    }

    /// Port of `Game.exe` RVA `0x13d480` (VA `0x53d480`, `ai_police_nastenka::PanoveHrajeteSiNaPoldy`).
    ///
    /// Returns whether the police bulletin is currently on duty.
    pub fn is_on_duty(&self) -> bool {
        self.on_duty != 0
    }

    /// Port of `Game.exe` RVA `0x13d490` (VA `0x53d490`, `ai_police_nastenka::MakamSefe`).
    ///
    /// Sets the police on-duty flag.
    pub fn set_on_duty(&mut self, on: bool) {
        self.on_duty = u8::from(on);
    }

    /// Port of `Game.exe` RVA `0x13d4a0` (VA `0x53d4a0`, `ai_police_nastenka::SemTrefenaLocklaKurva`).
    ///
    /// Returns `true` if `actor` is an `ACTOR_ENTITY` or `ACTOR_PLAYER` participating in any
    /// active police action (either as suspect or as an officer member).
    pub fn is_actor_in_police_action(
        &self,
        actor: ActorReferenceId,
        host: &impl PoliceBulletinHost,
    ) -> bool {
        let actor_type = host.actor_type(actor);
        if actor_type != Some(ACTOR_ENTITY) && actor_type != Some(ACTOR_PLAYER) {
            return false;
        }
        for action in &self.actions {
            if action.suspect == Some(actor) || action.members.contains(&actor) {
                return true;
            }
        }
        false
    }

    /// Port of `Game.exe` RVA `0x13d530` (VA `0x53d530`, `ai_police_nastenka::VseckyUbozakyStopni`).
    ///
    /// Freezes non-police bystander entities in the mission and active lists, hides city traffic,
    /// pauses railways, and freezes the tracked customer entity (if any).
    pub fn freeze_bystanders(
        &self,
        officer: ActorReferenceId,
        suspect: ActorReferenceId,
        host: &mut impl PoliceBulletinHost,
    ) {
        let all_actors = host.mission_actors();
        for entity in all_actors {
            if host.actor_type(entity) == Some(ACTOR_ENTITY)
                && entity != officer
                && entity != suspect
                && host.entity_faction(entity) != Some(ENTITY_FACTION_POLICE)
            {
                host.adjust_entity_ai_state(entity, ENTITY_STATE_STOPPED);
            }
        }
        let active_actors = host.active_actors();
        for entity in active_actors {
            if entity != officer
                && entity != suspect
                && host.actor_type(entity) == Some(ACTOR_ENTITY)
                && host.entity_faction(entity) != Some(ENTITY_FACTION_POLICE)
            {
                host.adjust_entity_ai_state(entity, ENTITY_STATE_STOPPED);
            }
        }
        host.set_traffic_visible(false);
        host.set_railway_cutscene_paused(true);
        if let Some(customer) = self.customer {
            host.adjust_entity_ai_state(customer, ENTITY_STATE_STOPPED);
        }
    }

    /// Port of `Game.exe` RVA `0x13d610` (VA `0x53d610`, `ai_police_nastenka::VseckyUbozakyRozejdi`).
    ///
    /// Unfreezes bystander entities in the mission and active lists (preserving native loop
    /// predicates), restores city traffic and railways, and unfreezes the tracked customer.
    pub fn resume_bystanders(
        &self,
        officer: ActorReferenceId,
        suspect: ActorReferenceId,
        host: &mut impl PoliceBulletinHost,
    ) {
        let all_actors = host.mission_actors();
        for entity in all_actors {
            if host.actor_type(entity) == Some(ACTOR_ENTITY)
                && entity != officer
                && entity != suspect
            {
                host.adjust_entity_ai_state(entity, -ENTITY_STATE_STOPPED);
            }
        }
        let active_actors = host.active_actors();
        for entity in active_actors {
            if host.actor_type(entity) == Some(ACTOR_ENTITY)
                && host.entity_faction(entity) != Some(ENTITY_FACTION_POLICE)
            {
                host.adjust_entity_ai_state(entity, -ENTITY_STATE_STOPPED);
            }
        }
        host.set_traffic_visible(true);
        host.set_railway_cutscene_paused(false);
        if let Some(customer) = self.customer {
            host.adjust_entity_ai_state(customer, -ENTITY_STATE_STOPPED);
        }
    }

    /// Port of `Game.exe` RVA `0x13d6e0` (VA `0x53d6e0`, `ai_police_nastenka::HosiPrkynkujete`).
    ///
    /// Returns `true` if any active action pursuing `suspect` currently has [`POLICEACT_F_KICKING`] set.
    pub fn is_kicking_suspect_driver(&self, suspect: ActorReferenceId) -> bool {
        self.actions.iter().any(|action| {
            action.suspect == Some(suspect) && (action.flags & POLICEACT_F_KICKING) != 0
        })
    }

    /// Port of `Game.exe` RVA `0x13d740` (VA `0x53d740`, `ai_police_nastenka::TuMasZakaznika`).
    ///
    /// Assigns the tracked customer entity (`None` clears it).
    pub fn set_customer(&mut self, entity: Option<ActorReferenceId>) {
        self.customer = entity;
    }

    /// Port of `Game.exe` RVA `0x13d750` (VA `0x53d750`, `ai_police_nastenka::KonecSmeny`).
    ///
    /// Finishes every active police action from back to front and clears all animation items.
    pub fn end_shift(&mut self, host: &mut impl PoliceBulletinHost) {
        while let Some(action_id) = self.actions.last().map(|a| a.id) {
            self.finish_action(action_id, host);
        }
        self.clear_anim_items(host);
    }

    /// Port of `Game.exe` RVA `0x13d7b0` (VA `0x53d7b0`, `ai_police_nastenka::ZastavMotorizovaneJednotky`).
    ///
    /// Deactivates every motorized police patrol car and every officer seated inside it.
    pub fn stop_motorized_units(&mut self, host: &mut impl PoliceBulletinHost) {
        let mut i = self.actions.len();
        while i > 0 {
            i -= 1;
            if let Some(car) = self.actions[i].car {
                let mut j = self.actions[i].members.len();
                while j > 0 {
                    j -= 1;
                    let member = self.actions[i].members[j];
                    if host.human_car(member) == Some(car) {
                        host.actor_set_act_state(member, ACTSTATE_NONE);
                    }
                }
                host.sledovacka_remove_car(car);
                host.car_set_frame_on(car, false);
                let upper = host.car_get_upper_coll_on(car);
                host.car_set_dynamic_colls_on(car, false, upper);
                host.car_update(car, 1);
                host.actor_set_act_state(car, ACTSTATE_NONE);
            }
        }
    }

    /// Port of `Game.exe` RVA `0x13d8b0` (VA `0x53d8b0`, `ai_police_nastenka::SrackyPryc`).
    ///
    /// Unlinks, hides, and releases every frame stored in `ai_animitem_manager::items`
    /// (`ai_animitem_manager::Clear`, `jp_ai_prislusnici.cpp:1691-1701`).
    pub fn clear_anim_items(&mut self, host: &mut impl PoliceBulletinHost) {
        while let Some(item) = self.items.pop() {
            if let Some(frame) = item.frame {
                host.anim_item_unlink_frame(frame);
                host.anim_item_set_frame_on(frame, false);
                host.anim_item_release_frame(frame);
            }
        }
        self.items.clear();
    }

    /// Helper mirroring `ai_police_action::HosiKoncime` (`jp_ai_prislusnici.cpp:37-62`).
    fn end_action_at(
        &mut self,
        index: usize,
        actor: Option<ActorReferenceId>,
        except_actor: bool,
        host: &mut impl PoliceBulletinHost,
    ) {
        if index >= self.actions.len() {
            return;
        }
        if let Some(car) = self.actions[index].car {
            host.car_set_siren(car, false);
            host.car_del_frame_for_possible_coll(car);
            host.sledovacka_enable_change_tables(true);
            host.sledovacka_remove_car(car);
            self.actions[index].substate = self.actions[index].state;
            self.actions[index].state = POLICEACT_ENDED;
            for &member in &self.actions[index].members {
                if !except_actor || actor != Some(member) {
                    host.send_entity_event(member, None, ENTITY_EVENT_POLICE_NOCAR, None);
                }
            }
            if let Some(suspect) = self.actions[index].suspect {
                host.police_manager_archive_case(
                    suspect,
                    self.actions[index].suspect_car,
                    self.actions[index].on_foot,
                );
            }
        } else {
            let members = std::mem::take(&mut self.actions[index].members);
            for member in members {
                if !except_actor || actor != Some(member) {
                    host.send_entity_event(member, None, ENTITY_EVENT_POLICE_NOCAR, None);
                }
            }
            let action_id = self.actions[index].id;
            self.finish_action(action_id, host);
        }
    }
}

/// Helper mirroring `ai_police_action::EventVsem` (`jp_ai_prislusnici.cpp:65-73`).
fn broadcast_event(
    members: &[ActorReferenceId],
    sender: Option<ActorReferenceId>,
    event: u32,
    data_actor: Option<ActorReferenceId>,
    host: &mut impl PoliceBulletinHost,
) {
    for &member in members {
        if sender != Some(member) {
            host.send_entity_event(member, sender, event, data_actor);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{HashMap, HashSet};

    #[derive(Clone, Debug, PartialEq)]
    enum HostCall {
        CreateGroup(u32),
        AddEntityToGroup {
            group_id: u32,
            entity: ActorReferenceId,
            role: u32,
        },
        SpawnPolice(SpawnPoliceRequest),
        EntityEvent {
            recipient: ActorReferenceId,
            sender: Option<ActorReferenceId>,
            event: u32,
            data_actor: Option<ActorReferenceId>,
        },
        SledEnableChangeTables(bool),
        SledAddCarHunt(CarHuntRequest),
        SledRemoveCar(ActorReferenceId),
        CarSetSiren(ActorReferenceId, bool),
        CarDelFrameColl(ActorReferenceId),
        CarSetFrameOn(ActorReferenceId, bool),
        CarSetDynColls(ActorReferenceId, bool, bool),
        CarUpdate(ActorReferenceId, u32),
        ActorSetActState(ActorReferenceId, u32),
        ArchiveCase {
            suspect: ActorReferenceId,
            suspect_car: SuspectVehicle,
            on_foot: bool,
        },
        EscalateSuspect {
            suspect: ActorReferenceId,
            kill: bool,
        },
        AdjustAiState(ActorReferenceId, i32),
        SetTrafficVisible(bool),
        SetRailwayPaused(bool),
        UnlinkFrame(FrameKey),
        SetFrameOn(FrameKey, bool),
        ReleaseFrame(FrameKey),
        TickAction(u32, u32),
    }

    #[derive(Default)]
    struct MockHost {
        game_time: u32,
        next_random: u32,
        next_group_id: u32,
        existing_groups: HashSet<u32>,
        actor_types: HashMap<ActorReferenceId, u32>,
        human_cars: HashMap<ActorReferenceId, ActorReferenceId>,
        factions: HashMap<ActorReferenceId, u32>,
        entity_groups: HashMap<ActorReferenceId, u32>,
        upper_coll_on: HashMap<ActorReferenceId, bool>,
        seen_logs: HashMap<(ActorReferenceId, ActorReferenceId), u32>,
        world_pos: HashMap<ActorReferenceId, [f32; 3]>,
        world_dir: HashMap<ActorReferenceId, [f32; 3]>,
        line_obstructed: bool,
        sniffs: HashMap<(ActorReferenceId, ActorReferenceId), SniffObservation>,
        mission_actors_list: Vec<ActorReferenceId>,
        active_actors_list: Vec<ActorReferenceId>,
        ai_states: HashMap<ActorReferenceId, i32>,
        tick_outcomes: HashMap<u32, ActionTickOutcome>,
        calls: Vec<HostCall>,
    }

    impl MockHost {
        fn add_entity(&mut self, id: ActorReferenceId, faction: u32) {
            self.actor_types.insert(id, ACTOR_ENTITY);
            self.factions.insert(id, faction);
        }

        fn add_player(&mut self, id: ActorReferenceId) {
            self.actor_types.insert(id, ACTOR_PLAYER);
        }

        fn add_car(&mut self, id: ActorReferenceId, upper_coll: bool) {
            self.actor_types.insert(id, ACTOR_CAR);
            self.upper_coll_on.insert(id, upper_coll);
        }
    }

    impl PoliceBulletinHost for MockHost {
        fn game_time(&self) -> u32 {
            self.game_time
        }

        fn random_u32(&mut self, bound: u32) -> u32 {
            if bound == 0 {
                0
            } else {
                self.next_random % bound
            }
        }

        fn actor_type(&self, actor: ActorReferenceId) -> Option<u32> {
            self.actor_types.get(&actor).copied()
        }

        fn human_car(&self, actor: ActorReferenceId) -> Option<ActorReferenceId> {
            self.human_cars.get(&actor).copied()
        }

        fn entity_faction(&self, actor: ActorReferenceId) -> Option<u32> {
            self.factions.get(&actor).copied()
        }

        fn entity_group_id(&self, actor: ActorReferenceId) -> Option<u32> {
            self.entity_groups.get(&actor).copied()
        }

        fn group_exists(&self, group_id: u32) -> bool {
            self.existing_groups.contains(&group_id)
        }

        fn create_group(&mut self) -> u32 {
            self.next_group_id += 1;
            let id = self.next_group_id;
            self.existing_groups.insert(id);
            self.calls.push(HostCall::CreateGroup(id));
            id
        }

        fn add_entity_to_group(&mut self, group_id: u32, entity: ActorReferenceId, role: u32) {
            self.entity_groups.insert(entity, group_id);
            self.calls.push(HostCall::AddEntityToGroup {
                group_id,
                entity,
                role,
            });
        }

        fn spawn_police(&mut self, request: SpawnPoliceRequest) {
            self.calls.push(HostCall::SpawnPolice(request));
        }

        fn send_entity_event(
            &mut self,
            recipient: ActorReferenceId,
            sender: Option<ActorReferenceId>,
            event: u32,
            data_actor: Option<ActorReferenceId>,
        ) {
            self.calls.push(HostCall::EntityEvent {
                recipient,
                sender,
                event,
                data_actor,
            });
        }

        fn sledovacka_enable_change_tables(&mut self, enable: bool) {
            self.calls.push(HostCall::SledEnableChangeTables(enable));
        }

        fn sledovacka_add_car_hunt(&mut self, request: CarHuntRequest) {
            self.calls.push(HostCall::SledAddCarHunt(request));
        }

        fn sledovacka_remove_car(&mut self, car: ActorReferenceId) {
            self.calls.push(HostCall::SledRemoveCar(car));
        }

        fn car_set_siren(&mut self, car: ActorReferenceId, on: bool) {
            self.calls.push(HostCall::CarSetSiren(car, on));
        }

        fn car_del_frame_for_possible_coll(&mut self, car: ActorReferenceId) {
            self.calls.push(HostCall::CarDelFrameColl(car));
        }

        fn car_set_frame_on(&mut self, car: ActorReferenceId, on: bool) {
            self.calls.push(HostCall::CarSetFrameOn(car, on));
        }

        fn car_get_upper_coll_on(&self, car: ActorReferenceId) -> bool {
            self.upper_coll_on.get(&car).copied().unwrap_or(false)
        }

        fn car_set_dynamic_colls_on(&mut self, car: ActorReferenceId, on: bool, upper: bool) {
            self.calls.push(HostCall::CarSetDynColls(car, on, upper));
        }

        fn car_update(&mut self, car: ActorReferenceId, dt_ms: u32) {
            self.calls.push(HostCall::CarUpdate(car, dt_ms));
        }

        fn actor_set_act_state(&mut self, actor: ActorReferenceId, act_state: u32) {
            self.calls
                .push(HostCall::ActorSetActState(actor, act_state));
        }

        fn police_manager_archive_case(
            &mut self,
            suspect: ActorReferenceId,
            suspect_car: SuspectVehicle,
            on_foot: bool,
        ) {
            self.calls.push(HostCall::ArchiveCase {
                suspect,
                suspect_car,
                on_foot,
            });
        }

        fn police_manager_escalate_suspect(&mut self, suspect: ActorReferenceId, kill: bool) {
            self.calls.push(HostCall::EscalateSuspect { suspect, kill });
        }

        fn entity_character_log_seen_time(
            &self,
            entity: ActorReferenceId,
            target: ActorReferenceId,
        ) -> Option<u32> {
            self.seen_logs.get(&(entity, target)).copied()
        }

        fn actor_world_pos(&self, actor: ActorReferenceId) -> Option<[f32; 3]> {
            self.world_pos.get(&actor).copied()
        }

        fn actor_world_dir(&self, actor: ActorReferenceId) -> Option<[f32; 3]> {
            self.world_dir.get(&actor).copied()
        }

        fn test_line_h_static(&mut self, _pos: [f32; 3], _dir: [f32; 3]) -> bool {
            self.line_obstructed
        }

        fn entity_sniff(
            &mut self,
            entity: ActorReferenceId,
            suspect: ActorReferenceId,
        ) -> Option<SniffObservation> {
            self.sniffs.get(&(entity, suspect)).copied()
        }

        fn mission_actors(&self) -> Vec<ActorReferenceId> {
            self.mission_actors_list.clone()
        }

        fn active_actors(&self) -> Vec<ActorReferenceId> {
            self.active_actors_list.clone()
        }

        fn adjust_entity_ai_state(&mut self, entity: ActorReferenceId, delta: i32) {
            let entry = self.ai_states.entry(entity).or_insert(0);
            *entry = entry.wrapping_add(delta);
            self.calls.push(HostCall::AdjustAiState(entity, delta));
        }

        fn set_traffic_visible(&mut self, visible: bool) {
            self.calls.push(HostCall::SetTrafficVisible(visible));
        }

        fn set_railway_cutscene_paused(&mut self, paused: bool) {
            self.calls.push(HostCall::SetRailwayPaused(paused));
        }

        fn anim_item_unlink_frame(&mut self, frame: FrameKey) {
            self.calls.push(HostCall::UnlinkFrame(frame));
        }

        fn anim_item_set_frame_on(&mut self, frame: FrameKey, on: bool) {
            self.calls.push(HostCall::SetFrameOn(frame, on));
        }

        fn anim_item_release_frame(&mut self, frame: FrameKey) {
            self.calls.push(HostCall::ReleaseFrame(frame));
        }

        fn tick_action(&mut self, action: &mut PoliceAction, dt_ms: u32) -> ActionTickOutcome {
            self.calls.push(HostCall::TickAction(action.id, dt_ms));
            self.tick_outcomes
                .remove(&action.id)
                .unwrap_or(ActionTickOutcome::Continue)
        }
    }

    const PLAYER: ActorReferenceId = ActorReferenceId::from_existing(1);
    const COP_A: ActorReferenceId = ActorReferenceId::from_existing(10);
    const COP_B: ActorReferenceId = ActorReferenceId::from_existing(11);
    const COP_C: ActorReferenceId = ActorReferenceId::from_existing(12);
    const PATROL_CAR: ActorReferenceId = ActorReferenceId::from_existing(20);
    const SUSPECT_CAR: ActorReferenceId = ActorReferenceId::from_existing(21);
    const CIVILIAN: ActorReferenceId = ActorReferenceId::from_existing(30);
    const CUSTOMER: ActorReferenceId = ActorReferenceId::from_existing(31);

    #[test]
    fn allocate_action_id_increments_and_wraps() {
        let mut board = PoliceBulletin::for_shift_start();
        assert_eq!(board.allocate_action_id(), 0);
        assert_eq!(board.allocate_action_id(), 1);
        assert_eq!(board.next_id(), 2);

        board.next_id = u32::MAX;
        assert_eq!(board.allocate_action_id(), u32::MAX);
        assert_eq!(board.allocate_action_id(), 0);
    }

    #[test]
    fn on_duty_customer_and_destroy_storage() {
        let mut board = PoliceBulletin::for_shift_start();
        assert!(!board.is_on_duty());
        board.set_on_duty(true);
        assert!(board.is_on_duty());
        board.set_on_duty(false);
        assert!(!board.is_on_duty());

        assert_eq!(board.customer(), None);
        board.set_customer(Some(CUSTOMER));
        assert_eq!(board.customer(), Some(CUSTOMER));
        board.set_customer(None);
        assert_eq!(board.customer(), None);

        board.actions_mut().push(PoliceAction {
            id: 42,
            members: vec![COP_A],
            ..PoliceAction::default()
        });
        board.items_mut().push(PoliceAnimItem {
            frame: Some(FrameKey(7)),
            ..PoliceAnimItem::default()
        });
        let (dropped_actions, dropped_items) = board.destroy();
        assert_eq!((dropped_actions, dropped_items), (1, 1));
        assert!(board.actions().is_empty());
        assert!(board.items().is_empty());
    }

    #[test]
    fn dispatch_action_motorized_and_foot_modes_and_group_reuse() {
        let mut board = PoliceBulletin::for_shift_start();
        board.set_speed_factor(0.75);
        let mut host = MockHost {
            game_time: 5_000,
            next_random: 1_234,
            ..MockHost::default()
        };
        host.add_player(PLAYER);
        host.add_entity(COP_A, ENTITY_FACTION_POLICE);
        host.add_entity(COP_B, ENTITY_FACTION_POLICE);
        host.add_entity(COP_C, ENTITY_FACTION_POLICE);
        host.add_car(PATROL_CAR, true);
        host.add_car(SUSPECT_CAR, false);
        host.human_cars.insert(COP_A, PATROL_CAR);
        host.human_cars.insert(PLAYER, SUSPECT_CAR);

        // Rejects empty officers and non-entity leader.
        assert!(!board.dispatch_action(PLAYER, POLICEACT_KILL_CAR, &[], true, 0.0, &mut host));
        assert!(!board.dispatch_action(
            PLAYER,
            POLICEACT_KILL_CAR,
            &[PLAYER],
            true,
            0.0,
            &mut host
        ));

        // Motorized kill dispatch.
        assert!(board.dispatch_action(
            PLAYER,
            POLICEACT_KILL_CAR,
            &[COP_A, COP_B],
            true,
            0.0,
            &mut host
        ));
        let action0 = board.find_action_by_id(0).expect("action 0");
        assert_eq!(action0.state, POLICEACT_KILL_CAR);
        assert_eq!(action0.substate, POLICEACT_SUB_CAR);
        assert_eq!(action0.car, Some(PATROL_CAR));
        assert_eq!(
            action0.suspect_car,
            SuspectVehicle::Known(Some(SUSPECT_CAR))
        );
        assert!(!action0.on_foot);
        assert_eq!(action0.block_way_time, 1_234 + 5_000 + 60_000);
        assert_eq!(board.find_action_for_officer(COP_B).map(|a| a.id), Some(0));
        assert!(board.find_action_for_officer(COP_C).is_none());
        assert!(board.find_action_by_id(99).is_none());
        assert!(host
            .calls
            .contains(&HostCall::SledAddCarHunt(CarHuntRequest {
                car: PATROL_CAR,
                suspect: Some(PLAYER),
                flags: SLEDF_BOKOVKA,
                hunt_time: 60,
                target_pos: [0.0, 0.0, 0.0],
                speed_factor: 0.75,
            })));
        assert!(host
            .calls
            .contains(&HostCall::CarSetSiren(PATROL_CAR, true)));

        // Second action on same suspect on foot reuses existing group and recognizes suspect.
        host.calls.clear();
        assert!(board.dispatch_action(PLAYER, POLICEACT_FINE_CAR, &[COP_C], false, 0.0, &mut host));
        let action1 = board.find_action_by_id(1).expect("action 1");
        assert_eq!(action1.state, POLICEACT_FINE_FOOT);
        assert_eq!(action1.substate, POLICEACT_SUB_FOOT);
        assert_eq!(action1.car, None);
        assert_eq!(
            action1.suspect_car,
            SuspectVehicle::Known(Some(SUSPECT_CAR))
        );
        assert!(!host
            .calls
            .iter()
            .any(|c| matches!(c, HostCall::CreateGroup(_))));
        assert!(host.calls.contains(&HostCall::AddEntityToGroup {
            group_id: 1,
            entity: COP_C,
            role: 0,
        }));
        assert!(host
            .calls
            .contains(&HostCall::SpawnPolice(SpawnPoliceRequest {
                officer: COP_C,
                suspect: PLAYER,
                substate: ENTITY_SUB_POLICE_ACTION,
                mode: POLICEACTION_MODE_FINE,
                factor: 0.0,
                action_id: 1,
            })));
    }

    #[test]
    fn dispatch_arrest_barricade_and_unknown_mode() {
        let mut board = PoliceBulletin::for_shift_start();
        let mut host = MockHost::default();
        host.add_player(PLAYER);
        host.add_entity(COP_A, ENTITY_FACTION_POLICE);
        host.add_entity(COP_B, ENTITY_FACTION_POLICE);
        host.add_car(PATROL_CAR, false);

        // Arrest on foot (suspect not known -> SuspectVehicle::Unknown).
        assert!(board.dispatch_action(
            PLAYER,
            POLICEACT_ARREST_CAR,
            &[COP_A],
            false,
            0.0,
            &mut host
        ));
        let arrest = board.find_action_by_id(0).expect("arrest action");
        assert_eq!(arrest.state, POLICEACT_ARREST_FOOT);
        assert_eq!(arrest.suspect_car, SuspectVehicle::Unknown);
        assert!(!arrest.on_foot);

        // Barricade rejects mounted officer or non-human suspect, succeeds on foot.
        host.human_cars.insert(COP_B, PATROL_CAR);
        assert!(!board.dispatch_action(
            PLAYER,
            POLICEACT_BARRICADE,
            &[COP_B],
            false,
            2.5,
            &mut host
        ));
        host.human_cars.remove(&COP_B);
        assert!(!board.dispatch_action(
            PATROL_CAR,
            POLICEACT_BARRICADE,
            &[COP_B],
            false,
            2.5,
            &mut host
        ));
        assert!(board.dispatch_action(
            PLAYER,
            POLICEACT_BARRICADE,
            &[COP_B],
            false,
            2.5,
            &mut host
        ));
        let barricade = board.find_action_by_id(3).expect("barricade action");
        assert_eq!(barricade.state, POLICEACT_BARRICADE);
        assert!(host
            .calls
            .contains(&HostCall::SpawnPolice(SpawnPoliceRequest {
                officer: COP_B,
                suspect: PLAYER,
                substate: ENTITY_SUB_POLICE_BARRICADE,
                mode: 0,
                factor: 2.5,
                action_id: 3,
            })));

        // Unknown mode rejected cleanly.
        assert!(!board.dispatch_action(PLAYER, 99, &[COP_B], false, 0.0, &mut host));
    }

    #[test]
    fn finish_action_and_invalidate_actor_paths() {
        let mut board = PoliceBulletin::for_shift_start();
        let mut host = MockHost::default();
        host.add_player(PLAYER);
        host.add_entity(COP_A, ENTITY_FACTION_POLICE);
        host.add_entity(COP_B, ENTITY_FACTION_POLICE);
        host.add_car(PATROL_CAR, false);
        host.human_cars.insert(COP_A, PATROL_CAR);

        board.set_customer(Some(CUSTOMER));
        assert!(board.dispatch_action(
            PLAYER,
            POLICEACT_ARREST_CAR,
            &[COP_A, COP_B],
            true,
            0.0,
            &mut host
        ));

        // Invalidating customer clears it.
        board.invalidate_actor(CUSTOMER, &mut host);
        assert_eq!(board.customer(), None);

        // Invalidating one officer removes them but keeps action alive.
        board.invalidate_actor(COP_B, &mut host);
        assert_eq!(board.actions().len(), 1);
        assert_eq!(board.actions()[0].members, vec![COP_A]);

        // Invalidating patrol car converts ARREST_CAR -> ARREST_FOOT.
        board.invalidate_actor(PATROL_CAR, &mut host);
        assert_eq!(board.actions()[0].car, None);
        assert_eq!(board.actions()[0].state, POLICEACT_ARREST_FOOT);
        assert_eq!(board.actions()[0].substate, POLICEACT_SUB_FOOT);

        // Invalidating last officer finishes the action and archives the case.
        host.calls.clear();
        board.invalidate_actor(COP_A, &mut host);
        assert!(board.actions().is_empty());
        assert!(host.calls.contains(&HostCall::ArchiveCase {
            suspect: PLAYER,
            suspect_car: SuspectVehicle::Known(None),
            on_foot: true,
        }));

        // Invalidating suspect ends motorized action into POLICEACT_ENDED.
        assert!(board.dispatch_action(PLAYER, POLICEACT_KILL_CAR, &[COP_A], true, 0.0, &mut host));
        host.calls.clear();
        board.invalidate_actor(PLAYER, &mut host);
        assert_eq!(board.actions().len(), 1);
        assert_eq!(board.actions()[0].state, POLICEACT_ENDED);
        assert_eq!(board.actions()[0].substate, POLICEACT_KILL_CAR);
        assert!(host
            .calls
            .contains(&HostCall::CarSetSiren(PATROL_CAR, false)));
        assert!(host.calls.contains(&HostCall::SledRemoveCar(PATROL_CAR)));

        // Invalidating car of an ENDED action removes it completely.
        host.calls.clear();
        board.invalidate_actor(PATROL_CAR, &mut host);
        assert!(board.actions().is_empty());
        assert!(host.calls.contains(&HostCall::EntityEvent {
            recipient: COP_A,
            sender: None,
            event: ENTITY_EVENT_POLICE_NOCAR,
            data_actor: None,
        }));
        assert!(!board.finish_action(999, &mut host));
    }

    #[test]
    fn tick_countdown_and_caught_state() {
        let mut board = PoliceBulletin::for_shift_start();
        let mut host = MockHost::default();
        host.add_player(PLAYER);
        host.add_entity(COP_A, ENTITY_FACTION_POLICE);
        host.add_entity(COP_B, ENTITY_FACTION_POLICE);

        assert!(board.dispatch_action(PLAYER, POLICEACT_FINE_CAR, &[COP_A], true, 0.0, &mut host));
        assert!(board.dispatch_action(
            PLAYER,
            POLICEACT_ARREST_CAR,
            &[COP_B],
            true,
            0.0,
            &mut host
        ));
        host.calls.clear();

        assert!(!board.is_player_caught());
        board.mark_player_caught();
        assert_eq!(board.player_caught_time(), POLICE_PLAYER_CAUGHT_TIME_MS);

        // Tick runs back-to-front (action 1 then action 0) and decrements caught timer.
        host.tick_outcomes.insert(1, ActionTickOutcome::Finish);
        board.tick(5_000, &mut host);
        assert_eq!(board.player_caught_time(), 7_000);
        assert!(!board.is_player_caught());
        assert_eq!(board.actions().len(), 1);
        assert_eq!(board.actions()[0].id, 0);
        assert_eq!(host.calls[0], HostCall::TickAction(1, 5_000));
        assert!(host.calls.contains(&HostCall::TickAction(0, 5_000)));

        // Calling mark_player_caught when timer is already < 12000 must not raise it.
        board.mark_player_caught();
        assert_eq!(board.player_caught_time(), 7_000);

        board.tick(10_000, &mut host);
        assert_eq!(board.player_caught_time(), 0);
        assert!(board.is_player_caught());
    }

    #[test]
    fn escalations_order_changes_claim_and_warnings() {
        let mut board = PoliceBulletin::for_shift_start();
        let mut host = MockHost {
            game_time: 1_000,
            ..MockHost::default()
        };
        host.add_player(PLAYER);
        host.add_entity(COP_A, ENTITY_FACTION_POLICE);
        host.add_entity(COP_B, ENTITY_FACTION_POLICE);
        host.add_entity(COP_C, ENTITY_FACTION_POLICE);
        host.add_car(PATROL_CAR, false);
        host.human_cars.insert(COP_A, PATROL_CAR);

        // Motorized FINE_CAR + foot BARRICADE.
        assert!(board.dispatch_action(
            PLAYER,
            POLICEACT_FINE_CAR,
            &[COP_A, COP_B],
            true,
            0.0,
            &mut host
        ));
        assert!(board.dispatch_action(PLAYER, POLICEACT_BARRICADE, &[COP_C], true, 1.0, &mut host));
        host.calls.clear();

        // escalate_to_arrest upgrades FINE_CAR -> ARREST_CAR (SLEDF_ROBERTEK), skips BARRICADE.
        board.escalate_to_arrest(PLAYER, &mut host);
        assert_eq!(board.actions()[0].state, POLICEACT_ARREST_CAR);
        assert_eq!(board.actions()[1].state, POLICEACT_BARRICADE);
        assert!(host
            .calls
            .contains(&HostCall::SledAddCarHunt(CarHuntRequest {
                car: PATROL_CAR,
                suspect: Some(PLAYER),
                flags: SLEDF_ROBERTEK,
                hunt_time: 30,
                target_pos: [0.0, 0.0, 0.0],
                speed_factor: 1.0,
            })));
        assert!(host.calls.contains(&HostCall::EscalateSuspect {
            suspect: PLAYER,
            kill: false,
        }));

        // change_orders_to_arrest resets seen timers and ALSO converts BARRICADE (matches native C++).
        host.game_time = 2_500;
        board.actions_mut()[0].seen_time = 900;
        board.change_orders_to_arrest(PLAYER, &mut host);
        assert_eq!(board.actions()[0].last_seen, 2_500);
        assert_eq!(board.actions()[0].seen_time, 0);
        assert_eq!(board.actions()[1].state, POLICEACT_ARREST_FOOT);

        // escalate_to_kill upgrades ARREST_CAR -> KILL_CAR (SLEDF_BOKOVKA) and ARREST_FOOT -> KILL_FOOT.
        host.calls.clear();
        board.escalate_to_kill(PLAYER, &mut host);
        assert_eq!(board.actions()[0].state, POLICEACT_KILL_CAR);
        assert_eq!(board.actions()[1].state, POLICEACT_KILL_FOOT);
        assert!(host.calls.contains(&HostCall::EscalateSuspect {
            suspect: PLAYER,
            kill: true,
        }));

        // escalate_to_arrest / change_orders_to_arrest never downgrade KILL actions.
        board.escalate_to_arrest(PLAYER, &mut host);
        board.change_orders_to_arrest(PLAYER, &mut host);
        assert_eq!(board.actions()[0].state, POLICEACT_KILL_CAR);
        assert_eq!(board.actions()[1].state, POLICEACT_KILL_FOOT);

        // change_orders_to_kill updates sight timers and skips BARRICADE.
        host.game_time = 4_000;
        board.actions_mut()[1].state = POLICEACT_BARRICADE;
        board.change_orders_to_kill(PLAYER, &mut host);
        assert_eq!(board.actions()[0].last_seen, 4_000);
        assert_eq!(board.actions()[1].state, POLICEACT_BARRICADE);

        // broadcast_suspect_warned notifies all other officers in actions targeting suspect.
        host.calls.clear();
        board.broadcast_suspect_warned(PLAYER, COP_A, &mut host);
        assert!(host.calls.contains(&HostCall::EntityEvent {
            recipient: COP_B,
            sender: Some(COP_A),
            event: ENTITY_EVENT_POLICE_PATROL,
            data_actor: Some(PLAYER),
        }));
        assert!(!host.calls.iter().any(|c| matches!(
            c,
            HostCall::EntityEvent {
                recipient,
                event: ENTITY_EVENT_POLICE_PATROL,
                ..
            } if *recipient == COP_A
        )));

        // claim_suspect_and_dismiss_others notifies everyone except claiming officer.
        host.calls.clear();
        board.claim_suspect_and_dismiss_others(PLAYER, COP_A, &mut host);
        assert_eq!(board.actions().len(), 1);
        assert_eq!(board.actions()[0].state, POLICEACT_ENDED);
        assert!(host.calls.contains(&HostCall::EntityEvent {
            recipient: COP_B,
            sender: None,
            event: ENTITY_EVENT_POLICE_NOCAR,
            data_actor: None,
        }));
        assert!(!host.calls.iter().any(|c| matches!(
            c,
            HostCall::EntityEvent {
                recipient,
                event: ENTITY_EVENT_POLICE_NOCAR,
                ..
            } if *recipient == COP_A
        )));
    }

    #[test]
    fn suspect_sight_recognition_vehicle_change_and_queries() {
        let mut board = PoliceBulletin::for_shift_start();
        let mut host = MockHost {
            game_time: 10_000,
            ..MockHost::default()
        };
        host.add_player(PLAYER);
        host.add_entity(COP_A, ENTITY_FACTION_POLICE);
        host.add_car(PATROL_CAR, false);
        host.add_car(SUSPECT_CAR, false);
        host.human_cars.insert(COP_A, PATROL_CAR);
        host.human_cars.insert(PLAYER, SUSPECT_CAR);

        assert!(!board.is_suspect_pursued(PLAYER));
        assert!(board.dispatch_action(PLAYER, POLICEACT_KILL_CAR, &[COP_A], true, 0.0, &mut host));
        assert!(board.is_suspect_pursued(PLAYER));
        assert!(board.is_suspect_recognized(PLAYER, &host));
        assert!(board.is_actor_in_police_action(PLAYER, &host));
        assert!(board.is_actor_in_police_action(COP_A, &host));
        assert!(!board.is_actor_in_police_action(PATROL_CAR, &host));
        assert!(!board.is_actor_in_police_action(CIVILIAN, &host));

        // Recently seen query checks < 2000 ms window.
        assert!(!board.is_suspect_recently_seen(PLAYER, &host));
        host.seen_logs.insert((COP_A, PLAYER), 8_500);
        assert!(board.is_suspect_recently_seen(PLAYER, &host));
        host.seen_logs.insert((COP_A, PLAYER), 7_500);
        assert!(!board.is_suspect_recently_seen(PLAYER, &host));

        // Kicking driver flag query.
        assert!(!board.is_kicking_suspect_driver(PLAYER));
        board.actions_mut()[0].flags |= POLICEACT_F_KICKING;
        assert!(board.is_kicking_suspect_driver(PLAYER));

        // Unwitnessed vehicle change while in car chase records suspect world pos/dir/time.
        host.human_cars.remove(&PLAYER);
        host.world_pos.insert(COP_A, [0.0, 0.0, 0.0]);
        host.world_pos.insert(PLAYER, [50.0, 1.0, 2.0]);
        host.world_dir.insert(PLAYER, [0.0, 0.0, 1.0]);
        board.notify_suspect_vehicle_change(PLAYER, Some(SUSPECT_CAR), false, &mut host);
        assert_eq!(board.actions()[0].last_pos, [50.0, 1.0, 2.0]);
        assert_eq!(board.actions()[0].last_dir, [0.0, 0.0, 1.0]);
        assert_eq!(board.actions()[0].last_pos_time, 10_000);
        assert!(!board.actions()[0].on_foot);

        // Unwitnessed vehicle change on foot uses sensor Sniff.
        board.actions_mut()[0].substate = POLICEACT_SUB_FOOT;
        host.sniffs.insert(
            (COP_A, PLAYER),
            SniffObservation {
                pos: [12.0, 0.0, -4.0],
                dir: [-1.0, 0.0, 0.0],
                time: 9_900,
            },
        );
        board.notify_suspect_vehicle_change(PLAYER, Some(SUSPECT_CAR), false, &mut host);
        assert_eq!(board.actions()[0].last_pos, [12.0, 0.0, -4.0]);
        assert_eq!(board.actions()[0].last_dir, [-1.0, 0.0, 0.0]);
        assert_eq!(board.actions()[0].last_pos_time, 9_900);

        // Witnessed vehicle change (close & unobstructed line of sight) writes car + on_foot = true.
        host.world_pos.insert(PLAYER, [5.0, 0.0, 0.0]);
        host.line_obstructed = false;
        board.notify_suspect_vehicle_change(PLAYER, Some(SUSPECT_CAR), false, &mut host);
        assert_eq!(board.actions()[0].suspect_car, SuspectVehicle::Known(None));
        assert!(board.actions()[0].on_foot);

        // Force flag writes immediately even without sight.
        host.human_cars.insert(PLAYER, SUSPECT_CAR);
        board.notify_suspect_vehicle_change(PLAYER, None, true, &mut host);
        assert_eq!(
            board.actions()[0].suspect_car,
            SuspectVehicle::Known(Some(SUSPECT_CAR))
        );
        assert!(board.actions()[0].on_foot);
    }

    #[test]
    fn freeze_and_resume_bystanders_preserve_exact_predicates() {
        let mut board = PoliceBulletin::for_shift_start();
        let mut host = MockHost::default();
        host.add_player(PLAYER);
        host.add_entity(COP_A, ENTITY_FACTION_POLICE);
        host.add_entity(COP_B, ENTITY_FACTION_POLICE);
        host.add_entity(CIVILIAN, 1);
        host.add_entity(CUSTOMER, 1);
        host.mission_actors_list = vec![PLAYER, COP_A, COP_B, CIVILIAN];
        host.active_actors_list = vec![COP_A, CIVILIAN];
        board.set_customer(Some(CUSTOMER));

        board.freeze_bystanders(COP_A, PLAYER, &mut host);
        // CIVILIAN appears in both mission_actors and active_actors -> +20000.
        assert_eq!(
            host.ai_states.get(&CIVILIAN),
            Some(&(2 * ENTITY_STATE_STOPPED))
        );
        // COP_B is police -> untouched by freeze.
        assert_eq!(host.ai_states.get(&COP_B), None);
        // CUSTOMER -> +10000.
        assert_eq!(host.ai_states.get(&CUSTOMER), Some(&ENTITY_STATE_STOPPED));
        assert!(host.calls.contains(&HostCall::SetTrafficVisible(false)));
        assert!(host.calls.contains(&HostCall::SetRailwayPaused(true)));

        host.calls.clear();
        board.resume_bystanders(COP_A, PLAYER, &mut host);
        assert_eq!(host.ai_states.get(&CIVILIAN), Some(&0));
        // Native resume_bystanders omits the faction check on mission_actors -> COP_B gets -10000.
        assert_eq!(host.ai_states.get(&COP_B), Some(&-ENTITY_STATE_STOPPED));
        assert_eq!(host.ai_states.get(&CUSTOMER), Some(&0));
        assert!(host.calls.contains(&HostCall::SetTrafficVisible(true)));
        assert!(host.calls.contains(&HostCall::SetRailwayPaused(false)));
    }

    #[test]
    fn stop_motorized_units_clear_anim_items_and_end_shift() {
        let mut board = PoliceBulletin::for_shift_start();
        let mut host = MockHost::default();
        host.add_player(PLAYER);
        host.add_entity(COP_A, ENTITY_FACTION_POLICE);
        host.add_entity(COP_B, ENTITY_FACTION_POLICE);
        host.add_car(PATROL_CAR, true);
        host.human_cars.insert(COP_A, PATROL_CAR);
        // COP_B is outside the patrol car.

        assert!(board.dispatch_action(
            PLAYER,
            POLICEACT_KILL_CAR,
            &[COP_A, COP_B],
            true,
            0.0,
            &mut host
        ));
        board.items_mut().push(PoliceAnimItem {
            frame: Some(FrameKey(101)),
            ..PoliceAnimItem::default()
        });
        board.items_mut().push(PoliceAnimItem {
            frame: Some(FrameKey(102)),
            ..PoliceAnimItem::default()
        });

        host.calls.clear();
        board.stop_motorized_units(&mut host);
        assert_eq!(
            host.calls,
            vec![
                HostCall::ActorSetActState(COP_A, ACTSTATE_NONE),
                HostCall::SledRemoveCar(PATROL_CAR),
                HostCall::CarSetFrameOn(PATROL_CAR, false),
                HostCall::CarSetDynColls(PATROL_CAR, false, true),
                HostCall::CarUpdate(PATROL_CAR, 1),
                HostCall::ActorSetActState(PATROL_CAR, ACTSTATE_NONE),
            ]
        );

        // end_shift finishes remaining actions and clears anim items back-to-front.
        host.calls.clear();
        board.end_shift(&mut host);
        assert!(board.actions().is_empty());
        assert!(board.items().is_empty());
        assert_eq!(
            host.calls,
            vec![
                HostCall::ArchiveCase {
                    suspect: PLAYER,
                    suspect_car: SuspectVehicle::Known(None),
                    on_foot: true,
                },
                HostCall::UnlinkFrame(FrameKey(102)),
                HostCall::SetFrameOn(FrameKey(102), false),
                HostCall::ReleaseFrame(FrameKey(102)),
                HostCall::UnlinkFrame(FrameKey(101)),
                HostCall::SetFrameOn(FrameKey(101), false),
                HostCall::ReleaseFrame(FrameKey(101)),
            ]
        );

        // Direct clear_anim_items (`SrackyPryc`).
        board.items_mut().push(PoliceAnimItem {
            frame: Some(FrameKey(205)),
            ..PoliceAnimItem::default()
        });
        host.calls.clear();
        board.clear_anim_items(&mut host);
        assert!(board.items().is_empty());
        assert_eq!(
            host.calls,
            vec![
                HostCall::UnlinkFrame(FrameKey(205)),
                HostCall::SetFrameOn(FrameKey(205), false),
                HostCall::ReleaseFrame(FrameKey(205)),
            ]
        );
    }

    #[test]
    fn motorized_fine_and_arrest_dispatch_and_nan_guards() {
        let mut board = PoliceBulletin::for_shift_start();
        board.set_speed_factor(f32::NAN);
        assert_eq!(board.speed_factor(), 1.0);
        board.set_speed_factor(f32::INFINITY);
        assert_eq!(board.speed_factor(), 1.0);
        board.set_speed_factor(0.85);
        assert_eq!(board.speed_factor(), 0.85);

        let mut host = MockHost::default();
        host.add_player(PLAYER);
        host.add_entity(COP_A, ENTITY_FACTION_POLICE);
        host.add_entity(COP_B, ENTITY_FACTION_POLICE);
        host.add_car(PATROL_CAR, false);
        host.human_cars.insert(COP_A, PATROL_CAR);

        // Motorized FINE_CAR.
        assert!(board.dispatch_action(PLAYER, POLICEACT_FINE_CAR, &[COP_A], true, 0.0, &mut host));
        assert_eq!(board.actions()[0].state, POLICEACT_FINE_CAR);
        assert!(host
            .calls
            .contains(&HostCall::SledAddCarHunt(CarHuntRequest {
                car: PATROL_CAR,
                suspect: Some(PLAYER),
                flags: SLEDF_ZPET_NI_KROK,
                hunt_time: 15,
                target_pos: [0.0, 0.0, 0.0],
                speed_factor: 0.85,
            })));

        // Motorized ARREST_CAR.
        host.calls.clear();
        assert!(board.dispatch_action(
            PLAYER,
            POLICEACT_ARREST_CAR,
            &[COP_A],
            true,
            0.0,
            &mut host
        ));
        assert_eq!(board.actions()[1].state, POLICEACT_ARREST_CAR);
        assert!(host
            .calls
            .contains(&HostCall::SledAddCarHunt(CarHuntRequest {
                car: PATROL_CAR,
                suspect: Some(PLAYER),
                flags: SLEDF_ROBERTEK,
                hunt_time: 30,
                target_pos: [0.0, 0.0, 0.0],
                speed_factor: 0.85,
            })));

        // Barricade with NaN factor sanitizes to 0.0.
        host.calls.clear();
        assert!(board.dispatch_action(
            PLAYER,
            POLICEACT_BARRICADE,
            &[COP_B],
            false,
            f32::NAN,
            &mut host
        ));
        assert!(host
            .calls
            .contains(&HostCall::SpawnPolice(SpawnPoliceRequest {
                officer: COP_B,
                suspect: PLAYER,
                substate: ENTITY_SUB_POLICE_BARRICADE,
                mode: 0,
                factor: 0.0,
                action_id: 2,
            })));

        // Non-finite world position/direction during vehicle change does not corrupt last_pos/last_dir.
        host.world_pos.insert(COP_A, [f32::NAN, 0.0, 0.0]);
        host.world_pos.insert(PLAYER, [f32::INFINITY, 0.0, 0.0]);
        host.world_dir.insert(PLAYER, [0.0, f32::NAN, 0.0]);
        host.seen_logs.insert((COP_A, PLAYER), 0);
        board.notify_suspect_vehicle_change(PLAYER, Some(SUSPECT_CAR), false, &mut host);
        assert_eq!(board.actions()[0].last_pos, [0.0, 0.0, 0.0]);
        assert_eq!(board.actions()[0].last_dir, [1.0, 0.0, 0.0]);
    }

    #[test]
    fn record_description_and_tick_escalation_outcomes() {
        let mut board = PoliceBulletin::for_shift_start();
        let mut host = MockHost::default();
        host.add_player(PLAYER);
        host.add_entity(COP_A, ENTITY_FACTION_POLICE);
        host.add_car(SUSPECT_CAR, false);

        assert!(board.dispatch_action(PLAYER, POLICEACT_FINE_CAR, &[COP_A], false, 0.0, &mut host));
        assert!(!board.is_suspect_recognized(PLAYER, &host));

        // Recording suspect on foot marks suspect_car = Known(None) and on_foot = true.
        board.record_suspect_description(PLAYER, &host);
        assert_eq!(board.actions()[0].suspect_car, SuspectVehicle::Known(None));
        assert!(board.actions()[0].on_foot);
        assert!(board.is_suspect_recognized(PLAYER, &host));

        // Recording suspect later entering a car updates suspect_car while keeping on_foot = true.
        host.human_cars.insert(PLAYER, SUSPECT_CAR);
        board.record_suspect_description(PLAYER, &host);
        assert_eq!(
            board.actions()[0].suspect_car,
            SuspectVehicle::Known(Some(SUSPECT_CAR))
        );
        assert!(board.actions()[0].on_foot);

        // Tick handling EscalateArrest, EscalateKill, and End outcomes.
        host.tick_outcomes
            .insert(0, ActionTickOutcome::EscalateArrest(PLAYER));
        board.tick(100, &mut host);
        assert_eq!(board.actions()[0].state, POLICEACT_ARREST_FOOT);

        host.tick_outcomes
            .insert(0, ActionTickOutcome::EscalateKill(PLAYER));
        board.tick(100, &mut host);
        assert_eq!(board.actions()[0].state, POLICEACT_KILL_FOOT);

        host.tick_outcomes.insert(
            0,
            ActionTickOutcome::End {
                actor: None,
                except_actor: false,
            },
        );
        board.tick(100, &mut host);
        assert!(board.actions().is_empty());
    }
}
