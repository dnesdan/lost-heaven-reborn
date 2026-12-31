//! Two-slot Mafia 1 human skeletal animation blender, catalog code mapper,
//! stride-synced playback delta helper, and deterministic animation-set cache.
//!
//! Models the two-slot cross-fade pattern used by `C_human` (`mafia-re`
//! `C_human.cpp:298`, blend speed `~0.004/ms`) and `C_animations_machine_de_luxe`
//! (`SetAnim` initial weights `0.95` outgoing / `0.05` incoming, `I3DANIMOP_ONCE`
//! = 1, `I3DANIMOP_LOOP` = 2) as a pure, host-agnostic state machine that emits
//! [`BlendTransitionCommands`] for the caller to apply to an `I3D_model`.
#![forbid(unsafe_code)]

use crate::animation_blending::{I3DANIMOP_LOOP, I3DANIMOP_ONCE};
use crate::animation_set_store::AnimationSetKey;

/// Blend weight ramp per millisecond (~222 ms full cross-fade, matching
/// `mafia-re C_human.cpp:298` `0.004f`).
pub const DEFAULT_BLEND_RATE_PER_MS: f32 = 0.0045;

/// Initial weight assigned to the incoming slot when starting a cross-fade,
/// matching `C_animations_machine_de_luxe::SetAnim` (`0.05f`).
const CROSSFADE_INCOMING_WEIGHT: f32 = 0.05;

/// Initial weight assigned to the outgoing slot when starting a cross-fade,
/// matching `C_animations_machine_de_luxe::SetAnim` (`0.95f`).
const CROSSFADE_OUTGOING_WEIGHT: f32 = 0.95;

/// Equipped weapon stance selecting the upper-byte bank in
/// `ORIGINAL_ANIMATION_CATALOG` (`0x0000`, `0x0200`, `0x0400`, `0x0800`).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash)]
pub enum HumanWeaponStance {
    #[default]
    Unarmed,
    Pistol,
    Smg,
    Rifle,
}

/// Logical locomotion / action state for a human actor.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash)]
pub enum HumanLocomotionKind {
    #[default]
    Idle,
    Walk,
    Run,
    Back,
    StrafeLeft,
    StrafeRight,
    CarDriver,
    FormulaDriver,
    CarPassenger,
    HitReaction,
    Death,
    MeleeSwing,
    MeleeBlock,
    Jump,
    Lockpick,
    AlertAim,
    Firing,
    Reload,
}

/// Alias for [`HumanLocomotionKind`] used by animation intent callers.
pub type HumanLocomotionIntent = HumanLocomotionKind;

/// Map a hit zone, crouch posture, and hit direction (`from_front`) to an authentic
/// Mafia 1 `ORIGINAL_ANIMATION_CATALOG` death clip code (`C_human::GetAnimIDForDeath`,
/// `GAME 0x57a630`).
///
/// Produces distinct clips across headshots, front/back chest hits, leg collapses,
/// and crouched deaths:
/// - Standing Head: `0x008a` (`smrt stoj hlava zepredu`) / `0x0089` (`smrt stoj hlava zezadu`)
/// - Standing Body: `0x0086` (`smrt stoj bricho A`) / `0x0083` (`smrt stoj zada A`)
/// - Standing Legs: `0x006a` (`smrt pad dozadu`) / `0x0070` (`smrt pad dopredu A`)
/// - Crouched Head: `0x0091` (`smrt drep hlava zepredu`) / `0x0090` (`smrt drep hlava zezadu`)
/// - Crouched Body: `0x008e` (`smrt drep bricho A`) / `0x008c` (`smrt drep zada A`)
/// - Crouched Legs: `0x008f` (`smrt drep bricho B`) / `0x008d` (`smrt drep zada B`)
pub fn death_anim_id_for_hit(
    hit_zone: crate::combat_gameplay::HitZone,
    crouching: bool,
    from_front: bool,
) -> u32 {
    use crate::combat_gameplay::HitZone;
    match (crouching, hit_zone, from_front) {
        (false, HitZone::Head, true) => 0x008a,
        (false, HitZone::Head, false) => 0x0089,
        (false, HitZone::Body, true) => 0x0086,
        (false, HitZone::Body, false) => 0x0083,
        (false, HitZone::Legs, true) => 0x006a,
        (false, HitZone::Legs, false) => 0x0070,
        (true, HitZone::Head, true) => 0x0091,
        (true, HitZone::Head, false) => 0x0090,
        (true, HitZone::Body, true) => 0x008e,
        (true, HitZone::Body, false) => 0x008c,
        (true, HitZone::Legs, true) => 0x008f,
        (true, HitZone::Legs, false) => 0x008d,
    }
}

/// Authentic Mafia 1 melee-block (`kryt`) animation filename (`C_human.cpp:2647-2656`)
/// for an optional retail `tables/predmety.def` `weapon_item_id` (`None` = unarmed).
pub fn melee_block_clip_name(weapon_item_id: Option<u16>) -> &'static str {
    match weapon_item_id {
        Some(crate::combat_gameplay::GAMEITEM_KNIFE) => "boj HPT nuz kryt.i3d",
        Some(crate::combat_gameplay::GAMEITEM_BASEBALL_BAT)
        | Some(crate::combat_gameplay::GAMEITEM_CROWBAR) => "boj HPT basb kryt.i3d",
        _ => "boj HPT box kryt.i3d",
    }
}

/// Map a retail `tables/predmety.def` weapon `item_id` (and holster flag) to an
/// authentic Mafia 1 [`HumanWeaponStance`]:
/// - Handguns (Colt 1911, revolvers) -> [`HumanWeaponStance::Pistol`]
/// - Thompson 1928 -> [`HumanWeaponStance::Smg`]
/// - Shotguns & Rifles (Pump Shotgun, Sawed-Off, Springfield, Mosin-Nagant) -> [`HumanWeaponStance::Rifle`]
/// - Holstered, melee, or throwables -> [`HumanWeaponStance::Unarmed`]
pub fn weapon_stance_for_item(item_id: u16, holstered: bool) -> HumanWeaponStance {
    if holstered || item_id == 0 {
        return HumanWeaponStance::Unarmed;
    }
    use crate::combat_gameplay::{mafia_weapon_spec, MafiaWeaponKind};
    match mafia_weapon_spec(item_id).map(|spec| spec.kind) {
        Some(MafiaWeaponKind::Pistol) => HumanWeaponStance::Pistol,
        Some(MafiaWeaponKind::Smg) => HumanWeaponStance::Smg,
        Some(MafiaWeaponKind::Shotgun | MafiaWeaponKind::Rifle) => HumanWeaponStance::Rifle,
        Some(MafiaWeaponKind::Melee | MafiaWeaponKind::Thrown) | None => {
            HumanWeaponStance::Unarmed
        }
    }
}

/// Authentic Mafia 1 firearm reload animation filename (`C_human::ai_start_fire_reload`,
/// `gun0{gun} stoj Reload.i3d` / `gun0{gun} drep Reload.i3d`) for the active weapon
/// stance, optional retail `item_id`, and crouch posture.
pub fn reload_clip_name(
    stance: HumanWeaponStance,
    weapon_item_id: Option<u16>,
    crouched: bool,
) -> Option<&'static str> {
    use crate::combat_gameplay::{
        GAMEITEM_COLT_1911, GAMEITEM_COLT_DETECTIVE, GAMEITEM_MOSIN_NAGANT, GAMEITEM_PUMP_SHOTGUN,
        GAMEITEM_SAWED_OFF, GAMEITEM_SPRINGFIELD, GAMEITEM_SW_MODEL_10, GAMEITEM_SW_MODEL_27,
        GAMEITEM_THOMPSON_1928,
    };
    let clip = match (weapon_item_id, stance, crouched) {
        (Some(GAMEITEM_COLT_DETECTIVE | GAMEITEM_SW_MODEL_27 | GAMEITEM_SW_MODEL_10), _, false) => {
            "gun01 stoj Reload.i3d"
        }
        (Some(GAMEITEM_COLT_DETECTIVE | GAMEITEM_SW_MODEL_27 | GAMEITEM_SW_MODEL_10), _, true) => {
            "gun01 drep Reload.i3d"
        }
        (Some(GAMEITEM_COLT_1911), _, false) => "gun02 stoj Reload.i3d",
        (Some(GAMEITEM_COLT_1911), _, true) => "gun02 drep Reload.i3d",
        (Some(GAMEITEM_SPRINGFIELD | GAMEITEM_MOSIN_NAGANT), _, false) => "gun03 stoj Reload.i3d",
        (Some(GAMEITEM_SPRINGFIELD | GAMEITEM_MOSIN_NAGANT), _, true) => "gun03 drep Reload.i3d",
        (Some(GAMEITEM_THOMPSON_1928), _, false) => "gun04 stoj Reload.i3d",
        (Some(GAMEITEM_THOMPSON_1928), _, true) => "gun04 drep Reload.i3d",
        (Some(GAMEITEM_SAWED_OFF), _, false) => "gun07 stoj Reload.i3d",
        (Some(GAMEITEM_SAWED_OFF), _, true) => "gun07 drep Reload.i3d",
        (Some(GAMEITEM_PUMP_SHOTGUN), _, false) => "gun08 stoj Reload.i3d",
        (Some(GAMEITEM_PUMP_SHOTGUN), _, true) => "gun08 drep Reload.i3d",
        (_, HumanWeaponStance::Pistol, false) => "gun02 stoj Reload.i3d",
        (_, HumanWeaponStance::Pistol, true) => "gun02 drep Reload.i3d",
        (_, HumanWeaponStance::Smg, false) => "gun04 stoj Reload.i3d",
        (_, HumanWeaponStance::Smg, true) => "gun04 drep Reload.i3d",
        (_, HumanWeaponStance::Rifle, false) => "gun03 stoj Reload.i3d",
        (_, HumanWeaponStance::Rifle, true) => "gun03 drep Reload.i3d",
        (_, HumanWeaponStance::Unarmed, _) => return None,
    };
    Some(clip)
}

/// Complete animation selection key combining weapon stance, locomotion kind,
/// and crouch posture.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash)]
pub struct HumanAnimKey {
    pub stance: HumanWeaponStance,
    pub loco: HumanLocomotionKind,
    pub crouched: bool,
}

impl HumanAnimKey {
    /// Construct a standing [`HumanAnimKey`] from a weapon stance and locomotion kind.
    pub const fn new(stance: HumanWeaponStance, loco: HumanLocomotionKind) -> Self {
        Self {
            stance,
            loco,
            crouched: false,
        }
    }

    /// Construct a [`HumanAnimKey`] with explicit crouch posture.
    pub const fn new_crouched(
        stance: HumanWeaponStance,
        loco: HumanLocomotionKind,
        crouched: bool,
    ) -> Self {
        Self {
            stance,
            loco,
            crouched,
        }
    }

    /// Return a copy of this key with `crouched` set to the requested posture.
    pub const fn with_crouch(mut self, crouched: bool) -> Self {
        self.crouched = crouched;
        self
    }
}

/// Map a [`HumanAnimKey`] to `(primary_code, fallback_code)` matching
/// [`crate::animation_catalog::ORIGINAL_ANIMATION_CATALOG`].
pub fn catalog_codes_for(key: HumanAnimKey) -> (u32, u32) {
    match key.loco {
        // AutoRidicStativ.i3d / AutoRidicVolant.i3d
        HumanLocomotionKind::CarDriver => (0x00f6, 0x00f9),
        // FormuleStativ.i3d / FormuleVolant.i3d
        HumanLocomotionKind::FormulaDriver => (0x00f7, 0x00fa),
        // AutoSpolStativ.i3d / AutoRidicStativ.i3d
        HumanLocomotionKind::CarPassenger => (0x00f8, 0x00f6),
        // zasah Sm bricho.i3d / zasah Sm rameno FR.i3d
        HumanLocomotionKind::HitReaction => (0x00ca, 0x00c4),
        // smrt stoj bricho A.I3D / smrt pad dozadu.I3D
        HumanLocomotionKind::Death => (0x0086, 0x006a),
        // boj basb z LH.i3d / boj box L direct.i3d
        HumanLocomotionKind::MeleeSwing => (0x00a9, 0x00b9),
        // boj HPT box L direct.i3d / boj HPT basb LH.i3d (catalog fallback for `kryt` guard stance)
        HumanLocomotionKind::MeleeBlock => (0x00bf, 0x00ae),
        // jump1.i3d / !doskok.i3d
        HumanLocomotionKind::Jump => (0x005f, 0x0067),
        // KradeniAuta01.i3d / breath01a.i3d
        HumanLocomotionKind::Lockpick => (0x00f5, 0x0001),
        // Stance- & posture-aware aiming clips:
        // Pistol: `enm streh pis stat A.i3d` / `enm roh pis drep stat L.i3d`
        // SMG (Thompson): `enm streh sapik stat A.i3d` / `enm roh puska drep stat L.i3d`
        // Rifle/Shotgun: `enm streh puska stat A.i3d` / `enm roh puska drep stat L.i3d`
        HumanLocomotionKind::AlertAim => match (key.stance, key.crouched) {
            (HumanWeaponStance::Pistol, false) => (0x0222, 0x0201),
            (HumanWeaponStance::Pistol, true) => (0x404e, 0x4001),
            (HumanWeaponStance::Smg, false) => (0x0822, 0x0401),
            (HumanWeaponStance::Smg, true) => (0x804e, 0x8001),
            (HumanWeaponStance::Rifle, false) => (0x0422, 0x0801),
            (HumanWeaponStance::Rifle, true) => (0x804e, 0x8001),
            (HumanWeaponStance::Unarmed, false) => (0x0015, 0x0001),
            (HumanWeaponStance::Unarmed, true) => (0x204e, 0x2001),
        },
        // Stance- & posture-aware firing clips:
        // Pistol: `enm roh pis stoj fire01 L.i3d` / `enm roh pis drep fire01 L.i3d`
        // SMG (Thompson): `enm roh sap stoj fire01 L.i3d` / `enm roh puska drep fire01 L.i3d`
        // Rifle/Shotgun: `enm roh brok stoj fire01 L.i3d` / `enm roh puska drep fire01 L.i3d`
        HumanLocomotionKind::Firing => match (key.stance, key.crouched) {
            (HumanWeaponStance::Pistol, false) => (0x0253, 0x0222),
            (HumanWeaponStance::Pistol, true) => (0x4053, 0x4001),
            (HumanWeaponStance::Smg, false) => (0x0854, 0x0822),
            (HumanWeaponStance::Smg, true) => (0x8053, 0x8001),
            (HumanWeaponStance::Rifle, false) => (0x0853, 0x0422),
            (HumanWeaponStance::Rifle, true) => (0x8053, 0x8001),
            (HumanWeaponStance::Unarmed, false) => (0x0253, 0x0222),
            (HumanWeaponStance::Unarmed, true) => (0x4053, 0x4001),
        },
        // Reload fallback codes when the named `gun0* Reload.i3d` extended clip
        // is absent in synthetic test fixtures (keeps the weapon's stance).
        HumanLocomotionKind::Reload => match (key.stance, key.crouched) {
            (HumanWeaponStance::Pistol, false) => (0x0201, 0x0001),
            (HumanWeaponStance::Pistol, true) => (0x4001, 0x0201),
            (HumanWeaponStance::Smg, false) => (0x0401, 0x0001),
            (HumanWeaponStance::Smg, true) => (0x8001, 0x0401),
            (HumanWeaponStance::Rifle, false) => (0x0801, 0x0001),
            (HumanWeaponStance::Rifle, true) => (0x8001, 0x0801),
            (HumanWeaponStance::Unarmed, false) => (0x0001, 0x0001),
            (HumanWeaponStance::Unarmed, true) => (0x2001, 0x0001),
        },
        _ => {
            let standing_base = match key.stance {
                HumanWeaponStance::Unarmed => 0x0000,
                HumanWeaponStance::Pistol => 0x0200,
                HumanWeaponStance::Smg => 0x0400,
                HumanWeaponStance::Rifle => 0x0800,
            };
            let base = if key.crouched {
                match key.stance {
                    HumanWeaponStance::Unarmed => 0x2000,
                    HumanWeaponStance::Pistol => 0x4000,
                    HumanWeaponStance::Smg | HumanWeaponStance::Rifle => 0x8000,
                }
            } else {
                standing_base
            };
            let offset = match key.loco {
                HumanLocomotionKind::Idle => 0x0001,
                HumanLocomotionKind::Run => 0x0005,
                HumanLocomotionKind::Walk => 0x0006,
                HumanLocomotionKind::Back => 0x0007,
                HumanLocomotionKind::StrafeLeft => 0x000b,
                HumanLocomotionKind::StrafeRight => 0x000c,
                HumanLocomotionKind::CarDriver
                | HumanLocomotionKind::FormulaDriver
                | HumanLocomotionKind::CarPassenger
                | HumanLocomotionKind::HitReaction
                | HumanLocomotionKind::Death
                | HumanLocomotionKind::MeleeSwing
                | HumanLocomotionKind::MeleeBlock
                | HumanLocomotionKind::Jump
                | HumanLocomotionKind::Lockpick
                | HumanLocomotionKind::AlertAim
                | HumanLocomotionKind::Firing
                | HumanLocomotionKind::Reload => unreachable!(),
            };
            let fallback = if key.crouched {
                standing_base | offset
            } else {
                offset
            };
            (base | offset, fallback)
        }
    }
}

/// Returns whether a locomotion kind loops (`I3DANIMOP_LOOP`) or plays once
/// (`I3DANIMOP_ONCE`). `HitReaction`, `Death`, `MeleeSwing`, `Jump`, `Firing`,
/// and `Reload` are one-shots; all others loop.
pub fn is_looping(loco: HumanLocomotionKind) -> bool {
    !matches!(
        loco,
        HumanLocomotionKind::HitReaction
            | HumanLocomotionKind::Death
            | HumanLocomotionKind::MeleeSwing
            | HumanLocomotionKind::Jump
            | HumanLocomotionKind::Firing
            | HumanLocomotionKind::Reload
    )
}

/// Returns the native `I3DANIMOP_*` option word (`i32`) for `loco`.
pub fn i3d_anim_op_for(loco: HumanLocomotionKind) -> i32 {
    if is_looping(loco) {
        I3DANIMOP_LOOP as i32
    } else {
        I3DANIMOP_ONCE as i32
    }
}

/// Authored ground-speed (m/s) for a locomotion clip, or `0.0` for stationary,
/// seated, or reactive clips.
pub fn nominal_speed_mps(loco: HumanLocomotionKind) -> f32 {
    match loco {
        HumanLocomotionKind::Walk => 1.75,
        HumanLocomotionKind::Run => 4.35,
        HumanLocomotionKind::Back => 1.35,
        HumanLocomotionKind::StrafeLeft | HumanLocomotionKind::StrafeRight => 1.65,
        HumanLocomotionKind::Idle
        | HumanLocomotionKind::CarDriver
        | HumanLocomotionKind::FormulaDriver
        | HumanLocomotionKind::CarPassenger
        | HumanLocomotionKind::HitReaction
        | HumanLocomotionKind::Death
        | HumanLocomotionKind::MeleeSwing
        | HumanLocomotionKind::MeleeBlock
        | HumanLocomotionKind::Jump
        | HumanLocomotionKind::Lockpick
        | HumanLocomotionKind::AlertAim
        | HumanLocomotionKind::Firing
        | HumanLocomotionKind::Reload => 0.0,
    }
}

/// Compute a stride-synchronized animation tick delta in milliseconds so foot
/// cadence tracks ground speed without ice-skating.
///
/// When `nominal_speed_mps(loco) > 0.1` and `actual_speed_mps` is finite and
/// `> 0.05`, scales `dt_ms` by `(actual_speed_mps / nominal).clamp(0.55, 1.55)`
/// with a minimum of `1` ms. Otherwise returns `dt_ms.max(1)` (clamped to
/// `i32::MAX`).
pub fn stride_synced_delta_ms(dt_ms: u32, actual_speed_mps: f32, loco: HumanLocomotionKind) -> i32 {
    let clamped_dt = dt_ms.min(i32::MAX as u32);
    let nominal = nominal_speed_mps(loco);
    if nominal > 0.1 && actual_speed_mps.is_finite() && actual_speed_mps > 0.05 {
        let scale = (actual_speed_mps / nominal).clamp(0.55, 1.55);
        let scaled = (f64::from(clamped_dt) * f64::from(scale)).round();
        if scaled <= 1.0 {
            1
        } else if scaled >= f64::from(i32::MAX) {
            i32::MAX
        } else {
            scaled as i32
        }
    } else {
        clamped_dt.max(1) as i32
    }
}

/// Commands emitted by [`HumanAnimBlender`] to synchronize an underlying
/// two-slot model animation controller.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BlendTransitionCommands {
    /// Optional new animation binding: `(slot, anim_set, initial_weight, i3d_anim_op)`.
    pub bind_slot: Option<(u32, AnimationSetKey, f32, i32)>,
    /// Target blend weights for slots 0 and 1 as `[(slot_0, weight_0), (slot_1, weight_1)]`.
    pub set_blends: [(u32, f32); 2],
    /// Slot that finished fading out (or was cleared by an instant switch) and
    /// should be unbound/stopped on the model.
    pub stop_inactive_slot: Option<u32>,
    /// `true` when at least one animation slot is currently active.
    pub any_active: bool,
}

/// Two-slot Mafia cross-fade state machine for a single human actor.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HumanAnimBlender {
    /// Currently primary animation slot (`0` or `1`).
    pub active_slot: u32,
    /// Logical key of the currently active animation, if any.
    pub active_key: Option<HumanAnimKey>,
    /// Animation sets currently bound to slots `0` and `1`.
    pub slot_sets: [Option<AnimationSetKey>; 2],
    /// Current blend weights for slots `0` and `1` (in `[0.0, 1.0]`).
    pub slot_weights: [f32; 2],
    /// `true` while cross-fading from `1 - active_slot` to `active_slot`.
    pub blending: bool,
}

impl HumanAnimBlender {
    /// Create a fresh, idle [`HumanAnimBlender`] with no bound slots.
    pub const fn new() -> Self {
        Self {
            active_slot: 0,
            active_key: None,
            slot_sets: [None, None],
            slot_weights: [0.0, 0.0],
            blending: false,
        }
    }

    /// Request a transition to `key` backed by `set`.
    ///
    /// - If `key` and `set` are already active on `active_slot`, returns a
    ///   no-op command with `any_active: true`.
    /// - If `instant` is `true` or no animation is active yet, binds slot `0` at
    ///   weight `1.0`, clears slot `1`, and disables blending.
    /// - Otherwise flips `new_slot = 1 - active_slot`, binds `set` at weight
    ///   `0.05` while setting the outgoing slot to `0.95`, and enables blending.
    pub fn request_transition(
        &mut self,
        key: HumanAnimKey,
        set: AnimationSetKey,
        instant: bool,
    ) -> BlendTransitionCommands {
        let current_slot = if self.active_slot == 0 { 0u32 } else { 1u32 };
        let current_idx = current_slot as usize;

        if self.active_key == Some(key) && self.slot_sets[current_idx] == Some(set) {
            return BlendTransitionCommands {
                bind_slot: None,
                set_blends: [(0, self.slot_weights[0]), (1, self.slot_weights[1])],
                stop_inactive_slot: None,
                any_active: true,
            };
        }

        let anim_op = i3d_anim_op_for(key.loco);
        let has_active = self.active_key.is_some() && self.slot_sets[current_idx].is_some();

        if instant || !has_active {
            let had_slot_1 = self.slot_sets[1].is_some();
            self.active_slot = 0;
            self.active_key = Some(key);
            self.slot_sets = [Some(set), None];
            self.slot_weights = [1.0, 0.0];
            self.blending = false;

            return BlendTransitionCommands {
                bind_slot: Some((0, set, 1.0, anim_op)),
                set_blends: [(0, 1.0), (1, 0.0)],
                stop_inactive_slot: if had_slot_1 { Some(1) } else { None },
                any_active: true,
            };
        }

        let old_slot = if self.blending {
            if self.slot_weights[0] >= self.slot_weights[1] {
                0u32
            } else {
                1u32
            }
        } else {
            current_slot
        };
        let new_slot = 1 - old_slot;
        self.slot_sets[new_slot as usize] = Some(set);
        self.slot_weights[new_slot as usize] = CROSSFADE_INCOMING_WEIGHT;
        self.slot_weights[old_slot as usize] = CROSSFADE_OUTGOING_WEIGHT;
        self.active_slot = new_slot;
        self.active_key = Some(key);
        self.blending = true;

        BlendTransitionCommands {
            bind_slot: Some((new_slot, set, CROSSFADE_INCOMING_WEIGHT, anim_op)),
            set_blends: [(0, self.slot_weights[0]), (1, self.slot_weights[1])],
            stop_inactive_slot: None,
            any_active: true,
        }
    }

    /// Advance an active cross-fade by `dt_ms` milliseconds.
    ///
    /// When the active slot's weight reaches `1.0`, snaps weights to `(1.0, 0.0)`
    /// for `(active_slot, other_slot)`, clears `slot_sets[other_slot]`, sets
    /// `blending = false`, and emits `stop_inactive_slot = Some(other_slot)`.
    pub fn advance_blend(&mut self, dt_ms: u32) -> BlendTransitionCommands {
        let active_slot = if self.active_slot == 0 { 0u32 } else { 1u32 };
        let active_idx = active_slot as usize;
        let other_idx = 1 - active_idx;

        if !self.blending {
            let any_active = self.slot_sets[0].is_some() || self.slot_sets[1].is_some();
            return BlendTransitionCommands {
                bind_slot: None,
                set_blends: [(0, self.slot_weights[0]), (1, self.slot_weights[1])],
                stop_inactive_slot: None,
                any_active,
            };
        }

        let delta = dt_ms as f32 * DEFAULT_BLEND_RATE_PER_MS;
        let next_active = self.slot_weights[active_idx] + delta;

        let stop_inactive_slot = if next_active >= 1.0 {
            self.slot_weights[active_idx] = 1.0;
            self.slot_weights[other_idx] = 0.0;
            self.blending = false;
            self.slot_sets[other_idx] = None;
            Some(other_idx as u32)
        } else {
            self.slot_weights[active_idx] = next_active.clamp(0.0, 1.0);
            self.slot_weights[other_idx] = (self.slot_weights[other_idx] - delta).clamp(0.0, 1.0);
            None
        };

        let any_active = self.slot_sets[0].is_some() || self.slot_sets[1].is_some();
        BlendTransitionCommands {
            bind_slot: None,
            set_blends: [(0, self.slot_weights[0]), (1, self.slot_weights[1])],
            stop_inactive_slot,
            any_active,
        }
    }

    /// Clear all active slots, keys, and blend state.
    pub fn reset(&mut self) {
        self.active_slot = 0;
        self.active_key = None;
        self.slot_sets = [None, None];
        self.slot_weights = [0.0, 0.0];
        self.blending = false;
    }
}

/// Deterministic, lightweight cache mapping Mafia catalog animation codes (`u32`)
/// to `Option<AnimationSetKey>` (supporting negative caching of missing assets).
///
/// Uses a compact `Vec<(u32, Option<AnimationSetKey>)>` to guarantee deterministic
/// iteration order and zero `HashMap` overhead.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct HumanAnimSetCache {
    entries: Vec<(u32, Option<AnimationSetKey>)>,
    // Actor-specific names must never replace a shared catalog entry.
    // Each successful anim_cache.Create owns one reference, including
    // when an alias resolves to a set also held by a numeric entry.
    replacements: Vec<(Box<str>, Option<AnimationSetKey>)>,
}

impl HumanAnimSetCache {
    /// Create an empty animation-set cache.
    pub const fn new() -> Self {
        Self {
            entries: Vec::new(),
            replacements: Vec::new(),
        }
    }

    pub(crate) fn resolve_replacement(
        &mut self,
        name: &str,
        load: impl FnOnce() -> Result<Option<AnimationSetKey>, String>,
    ) -> Result<Option<AnimationSetKey>, String> {
        if let Some((_, set)) = self
            .replacements
            .iter()
            .find(|(cached, _)| cached.eq_ignore_ascii_case(name))
        {
            return Ok(*set);
        }
        let set = load()?;
        self.replacements.push((name.into(), set));
        Ok(set)
    }

    /// Look up `code` in the cache.
    ///
    /// - `None`: cache miss (not yet queried).
    /// - `Some(None)`: cached negative lookup (clip missing/unavailable).
    /// - `Some(Some(key))`: cached loaded [`AnimationSetKey`].
    pub fn get(&self, code: u32) -> Option<Option<AnimationSetKey>> {
        self.entries
            .iter()
            .find(|&&(entry_code, _)| entry_code == code)
            .map(|&(_, key)| key)
    }

    /// Insert or update the cached entry for `code`, returning the previous
    /// cached value if `code` was already present.
    pub fn insert(
        &mut self,
        code: u32,
        key: Option<AnimationSetKey>,
    ) -> Option<Option<AnimationSetKey>> {
        if let Some((_, slot)) = self
            .entries
            .iter_mut()
            .find(|&&mut (entry_code, _)| entry_code == code)
        {
            let prev = *slot;
            *slot = key;
            return Some(prev);
        }
        self.entries.push((code, key));
        None
    }

    /// Return the cached value for `code`, or invoke `load(code)` on a miss and
    /// store the result (including `None` negative results).
    pub fn get_or_insert_with<F>(&mut self, code: u32, load: F) -> Option<AnimationSetKey>
    where
        F: FnOnce(u32) -> Option<AnimationSetKey>,
    {
        if let Some(cached) = self.get(code) {
            return cached;
        }
        let loaded = load(code);
        self.entries.push((code, loaded));
        loaded
    }

    /// Resolve a [`HumanAnimKey`] using [`catalog_codes_for`], trying the
    /// primary code first and falling back to the secondary code on miss/error.
    pub fn resolve_with<F>(&mut self, key: HumanAnimKey, mut load: F) -> Option<AnimationSetKey>
    where
        F: FnMut(u32) -> Option<AnimationSetKey>,
    {
        let (primary, fallback) = catalog_codes_for(key);
        if let Some(set) = self.get_or_insert_with(primary, &mut load) {
            return Some(set);
        }
        if fallback != primary {
            return self.get_or_insert_with(fallback, &mut load);
        }
        None
    }

    /// Returns `true` if `code` is present in the cache (loaded or negative).
    pub fn contains_code(&self, code: u32) -> bool {
        self.entries
            .iter()
            .any(|&(entry_code, _)| entry_code == code)
    }

    /// Number of cached codes and replacement names, including misses.
    pub fn len(&self) -> usize {
        self.entries.len() + self.replacements.len()
    }

    /// Returns `true` if no codes or replacement names have been cached.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty() && self.replacements.is_empty()
    }

    /// Iterate over every loaded [`AnimationSetKey`] in deterministic insertion
    /// order for zero-leak teardown/release.
    pub fn all_loaded_keys(&self) -> impl Iterator<Item = AnimationSetKey> + '_ {
        self.entries
            .iter()
            .filter_map(|&(_, key)| key)
            .chain(self.replacements.iter().filter_map(|(_, key)| *key))
    }

    /// Drain all entries from the cache and yield every loaded
    /// [`AnimationSetKey`] in deterministic insertion order.
    pub fn drain_loaded_keys(&mut self) -> impl Iterator<Item = AnimationSetKey> + '_ {
        self.entries
            .drain(..)
            .filter_map(|(_, key)| key)
            .chain(self.replacements.drain(..).filter_map(|(_, key)| key))
    }

    /// Clear all cached entries. Callers should release keys from
    /// [`Self::all_loaded_keys`] beforehand (or use [`Self::drain_loaded_keys`]).
    pub fn clear(&mut self) {
        self.entries.clear();
        self.replacements.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::animation_catalog::ORIGINAL_ANIMATION_CATALOG;
    use crate::animation_set_store::AnimationSetArena;

    const ALL_STANCES: [HumanWeaponStance; 4] = [
        HumanWeaponStance::Unarmed,
        HumanWeaponStance::Pistol,
        HumanWeaponStance::Smg,
        HumanWeaponStance::Rifle,
    ];

    const ALL_LOCOS: [HumanLocomotionKind; 18] = [
        HumanLocomotionKind::Idle,
        HumanLocomotionKind::Walk,
        HumanLocomotionKind::Run,
        HumanLocomotionKind::Back,
        HumanLocomotionKind::StrafeLeft,
        HumanLocomotionKind::StrafeRight,
        HumanLocomotionKind::CarDriver,
        HumanLocomotionKind::FormulaDriver,
        HumanLocomotionKind::CarPassenger,
        HumanLocomotionKind::HitReaction,
        HumanLocomotionKind::Death,
        HumanLocomotionKind::MeleeSwing,
        HumanLocomotionKind::MeleeBlock,
        HumanLocomotionKind::Jump,
        HumanLocomotionKind::Lockpick,
        HumanLocomotionKind::AlertAim,
        HumanLocomotionKind::Firing,
        HumanLocomotionKind::Reload,
    ];

    fn catalog_filename(code: u32) -> Option<&'static [u8]> {
        ORIGINAL_ANIMATION_CATALOG
            .iter()
            .find(|entry| entry.code == code)
            .and_then(|entry| entry.filename)
    }

    #[test]
    fn catalog_codes_cover_every_stance_and_locomotion_authentically() {
        // Explicit spot checks for all non-stance-banked actions.
        for stance in ALL_STANCES {
            assert_eq!(
                catalog_codes_for(HumanAnimKey::new(stance, HumanLocomotionKind::CarDriver)),
                (0x00f6, 0x00f9)
            );
            assert_eq!(
                catalog_codes_for(HumanAnimKey::new(
                    stance,
                    HumanLocomotionKind::FormulaDriver
                )),
                (0x00f7, 0x00fa)
            );
            assert_eq!(
                catalog_codes_for(HumanAnimKey::new(stance, HumanLocomotionKind::CarPassenger)),
                (0x00f8, 0x00f6)
            );
            assert_eq!(
                catalog_codes_for(HumanAnimKey::new(stance, HumanLocomotionKind::HitReaction)),
                (0x00ca, 0x00c4)
            );
            assert_eq!(
                catalog_codes_for(HumanAnimKey::new(stance, HumanLocomotionKind::Death)),
                (0x0086, 0x006a)
            );
            assert_eq!(
                catalog_codes_for(HumanAnimKey::new(stance, HumanLocomotionKind::MeleeSwing)),
                (0x00a9, 0x00b9)
            );
        }

        // Verify authentic Mafia 1 filenames in ORIGINAL_ANIMATION_CATALOG.
        assert_eq!(
            catalog_filename(0x00f6),
            Some(b"AutoRidicStativ.i3d".as_slice())
        );
        assert_eq!(
            catalog_filename(0x00f9),
            Some(b"AutoRidicVolant.i3d".as_slice())
        );
        assert_eq!(
            catalog_filename(0x00f8),
            Some(b"AutoSpolStativ.i3d".as_slice())
        );
        assert_eq!(
            catalog_filename(0x00ca),
            Some(b"zasah Sm bricho.i3d".as_slice())
        );
        assert_eq!(
            catalog_filename(0x00c4),
            Some(b"zasah Sm rameno FR.i3d".as_slice())
        );
        assert_eq!(
            catalog_filename(0x0086),
            Some(b"smrt stoj bricho A.i3d".as_slice())
        );
        assert_eq!(
            catalog_filename(0x006a),
            Some(b"smrt pad dozadu.I3D".as_slice())
        );
        assert_eq!(
            catalog_filename(0x00a9),
            Some(b"boj basb z LH.i3d".as_slice())
        );
        assert_eq!(
            catalog_filename(0x00b9),
            Some(b"boj box L direct.i3d".as_slice())
        );

        // Verify stance-banked locomotion codes and unarmed fallbacks.
        let stance_bases = [
            (HumanWeaponStance::Unarmed, 0x0000u32),
            (HumanWeaponStance::Pistol, 0x0200u32),
            (HumanWeaponStance::Smg, 0x0400u32),
            (HumanWeaponStance::Rifle, 0x0800u32),
        ];
        let loco_offsets = [
            (HumanLocomotionKind::Idle, 0x0001u32),
            (HumanLocomotionKind::Run, 0x0005u32),
            (HumanLocomotionKind::Walk, 0x0006u32),
            (HumanLocomotionKind::Back, 0x0007u32),
            (HumanLocomotionKind::StrafeLeft, 0x000bu32),
            (HumanLocomotionKind::StrafeRight, 0x000cu32),
        ];

        for (stance, base) in stance_bases {
            for (loco, offset) in loco_offsets {
                let (primary, fallback) = catalog_codes_for(HumanAnimKey::new(stance, loco));
                assert_eq!(primary, base | offset);
                assert_eq!(fallback, offset);
            }
        }

        // Every single primary and fallback code across all standing + crouched
        // combinations must exist in ORIGINAL_ANIMATION_CATALOG.
        let mut checked_pairs = 0usize;
        for stance in ALL_STANCES {
            for loco in ALL_LOCOS {
                for crouched in [false, true] {
                    let (primary, fallback) =
                        catalog_codes_for(HumanAnimKey::new_crouched(stance, loco, crouched));
                    assert!(
                        catalog_filename(primary).is_some(),
                        "primary code 0x{primary:04x} for ({stance:?}, {loco:?}, crouched={crouched}) missing from catalog"
                    );
                    assert!(
                        catalog_filename(fallback).is_some(),
                        "fallback code 0x{fallback:04x} for ({stance:?}, {loco:?}, crouched={crouched}) missing from catalog"
                    );
                    checked_pairs += 1;
                }
            }
        }
        assert_eq!(checked_pairs, 144);

        // Verify authentic Mafia 1 crouch banks (0x2000 unarmed, 0x4000 pistol, 0x8000 SMG)
        // and Jump / Lockpick / AlertAim / Firing action codes.
        assert_eq!(
            catalog_codes_for(HumanAnimKey::new_crouched(
                HumanWeaponStance::Unarmed,
                HumanLocomotionKind::Idle,
                true
            )),
            (0x2001, 0x0001)
        );
        assert_eq!(
            catalog_codes_for(HumanAnimKey::new_crouched(
                HumanWeaponStance::Pistol,
                HumanLocomotionKind::Walk,
                true
            )),
            (0x4006, 0x0206)
        );
        assert_eq!(
            catalog_codes_for(HumanAnimKey::new_crouched(
                HumanWeaponStance::Smg,
                HumanLocomotionKind::Run,
                true
            )),
            (0x8005, 0x0405)
        );
        assert_eq!(
            catalog_codes_for(HumanAnimKey::new(
                HumanWeaponStance::Unarmed,
                HumanLocomotionKind::Jump
            )),
            (0x005f, 0x0067)
        );
        assert_eq!(
            catalog_codes_for(HumanAnimKey::new(
                HumanWeaponStance::Unarmed,
                HumanLocomotionKind::Lockpick
            )),
            (0x00f5, 0x0001)
        );
        assert_eq!(
            catalog_codes_for(HumanAnimKey::new(
                HumanWeaponStance::Pistol,
                HumanLocomotionKind::AlertAim
            )),
            (0x0222, 0x0201)
        );
        assert_eq!(
            catalog_codes_for(HumanAnimKey::new(
                HumanWeaponStance::Pistol,
                HumanLocomotionKind::Firing
            )),
            (0x0253, 0x0222)
        );
        assert_eq!(catalog_filename(0x005f), Some(b"jump1.i3d".as_slice()));
        assert_eq!(
            catalog_filename(0x00f5),
            Some(b"KradeniAuta01.i3d".as_slice())
        );
        assert_eq!(
            catalog_filename(0x0222),
            Some(b"enm streh pis stat A.i3d".as_slice())
        );
        assert_eq!(
            catalog_filename(0x0253),
            Some(b"enm roh pis stoj fire01 L.i3d".as_slice())
        );

        // Two-handed Thompson (SMG) & Shotgun/Rifle aiming and firing stances.
        assert_eq!(
            catalog_codes_for(HumanAnimKey::new(
                HumanWeaponStance::Smg,
                HumanLocomotionKind::AlertAim
            )),
            (0x0822, 0x0401)
        );
        assert_eq!(
            catalog_filename(0x0822),
            Some(b"enm streh sapik stat A.i3d".as_slice())
        );
        assert_eq!(
            catalog_codes_for(HumanAnimKey::new(
                HumanWeaponStance::Smg,
                HumanLocomotionKind::Firing
            )),
            (0x0854, 0x0822)
        );
        assert_eq!(
            catalog_filename(0x0854),
            Some(b"enm roh sap stoj fire01 L.i3d".as_slice())
        );
        assert_eq!(
            catalog_codes_for(HumanAnimKey::new(
                HumanWeaponStance::Rifle,
                HumanLocomotionKind::AlertAim
            )),
            (0x0422, 0x0801)
        );
        assert_eq!(
            catalog_filename(0x0422),
            Some(b"enm streh puska stat A.i3d".as_slice())
        );
        assert_eq!(
            catalog_codes_for(HumanAnimKey::new(
                HumanWeaponStance::Rifle,
                HumanLocomotionKind::Firing
            )),
            (0x0853, 0x0422)
        );
        assert_eq!(
            catalog_filename(0x0853),
            Some(b"enm roh brok stoj fire01 L.i3d".as_slice())
        );
        // Crouched aiming & firing preserve stance-appropriate crouch banks.
        assert_eq!(
            catalog_codes_for(HumanAnimKey::new_crouched(
                HumanWeaponStance::Smg,
                HumanLocomotionKind::AlertAim,
                true
            )),
            (0x804e, 0x8001)
        );
        assert_eq!(
            catalog_codes_for(HumanAnimKey::new_crouched(
                HumanWeaponStance::Rifle,
                HumanLocomotionKind::Firing,
                true
            )),
            (0x8053, 0x8001)
        );
    }

    #[test]
    fn weapon_stance_and_reload_clip_selection_cover_all_weapon_families() {
        use crate::combat_gameplay::{
            GAMEITEM_BASEBALL_BAT, GAMEITEM_COLT_1911, GAMEITEM_COLT_DETECTIVE,
            GAMEITEM_FRAG_GRENADE, GAMEITEM_MOSIN_NAGANT, GAMEITEM_PUMP_SHOTGUN,
            GAMEITEM_SAWED_OFF, GAMEITEM_SPRINGFIELD, GAMEITEM_THOMPSON_1928,
        };
        assert_eq!(
            weapon_stance_for_item(GAMEITEM_COLT_1911, false),
            HumanWeaponStance::Pistol
        );
        assert_eq!(
            weapon_stance_for_item(GAMEITEM_COLT_1911, true),
            HumanWeaponStance::Unarmed
        );
        assert_eq!(
            weapon_stance_for_item(GAMEITEM_THOMPSON_1928, false),
            HumanWeaponStance::Smg
        );
        assert_eq!(
            weapon_stance_for_item(GAMEITEM_PUMP_SHOTGUN, false),
            HumanWeaponStance::Rifle
        );
        assert_eq!(
            weapon_stance_for_item(GAMEITEM_SPRINGFIELD, false),
            HumanWeaponStance::Rifle
        );
        assert_eq!(
            weapon_stance_for_item(GAMEITEM_BASEBALL_BAT, false),
            HumanWeaponStance::Unarmed
        );
        assert_eq!(
            weapon_stance_for_item(GAMEITEM_FRAG_GRENADE, false),
            HumanWeaponStance::Unarmed
        );

        assert_eq!(
            reload_clip_name(HumanWeaponStance::Pistol, Some(GAMEITEM_COLT_1911), false),
            Some("gun02 stoj Reload.i3d")
        );
        assert_eq!(
            reload_clip_name(HumanWeaponStance::Pistol, Some(GAMEITEM_COLT_1911), true),
            Some("gun02 drep Reload.i3d")
        );
        assert_eq!(
            reload_clip_name(
                HumanWeaponStance::Pistol,
                Some(GAMEITEM_COLT_DETECTIVE),
                false
            ),
            Some("gun01 stoj Reload.i3d")
        );
        assert_eq!(
            reload_clip_name(HumanWeaponStance::Smg, Some(GAMEITEM_THOMPSON_1928), false),
            Some("gun04 stoj Reload.i3d")
        );
        assert_eq!(
            reload_clip_name(HumanWeaponStance::Rifle, Some(GAMEITEM_PUMP_SHOTGUN), false),
            Some("gun08 stoj Reload.i3d")
        );
        assert_eq!(
            reload_clip_name(HumanWeaponStance::Rifle, Some(GAMEITEM_SAWED_OFF), true),
            Some("gun07 drep Reload.i3d")
        );
        assert_eq!(
            reload_clip_name(HumanWeaponStance::Rifle, Some(GAMEITEM_MOSIN_NAGANT), false),
            Some("gun03 stoj Reload.i3d")
        );
        assert_eq!(reload_clip_name(HumanWeaponStance::Unarmed, None, false), None);
    }

    #[test]
    fn rifle_stance_resolves_authentic_catalog_clips_standing_and_crouched() {
        let standing_cases = [
            (
                HumanLocomotionKind::Idle,
                0x0801u32,
                0x0001u32,
                b"breath04a.i3d".as_slice(),
            ),
            (
                HumanLocomotionKind::Run,
                0x0805u32,
                0x0005u32,
                b"run4.i3d".as_slice(),
            ),
            (
                HumanLocomotionKind::Walk,
                0x0806u32,
                0x0006u32,
                b"walk4.i3d".as_slice(),
            ),
            (
                HumanLocomotionKind::Back,
                0x0807u32,
                0x0007u32,
                b"back4.i3d".as_slice(),
            ),
            (
                HumanLocomotionKind::StrafeLeft,
                0x080bu32,
                0x000bu32,
                b"strafL4.i3d".as_slice(),
            ),
            (
                HumanLocomotionKind::StrafeRight,
                0x080cu32,
                0x000cu32,
                b"strafR4.i3d".as_slice(),
            ),
        ];

        for (loco, expected_primary, expected_fallback, expected_file) in standing_cases {
            let (primary, fallback) =
                catalog_codes_for(HumanAnimKey::new(HumanWeaponStance::Rifle, loco));
            assert_eq!(primary, expected_primary, "standing Rifle {loco:?}");
            assert_eq!(
                fallback, expected_fallback,
                "standing Rifle fallback {loco:?}"
            );
            assert_eq!(
                catalog_filename(primary),
                Some(expected_file),
                "standing Rifle filename for 0x{primary:04x}"
            );

            let (crouch_primary, crouch_fallback) = catalog_codes_for(HumanAnimKey::new_crouched(
                HumanWeaponStance::Rifle,
                loco,
                true,
            ));
            let offset = expected_primary & 0x00ff;
            assert_eq!(crouch_primary, 0x8000 | offset, "crouched Rifle {loco:?}");
            assert_eq!(
                crouch_fallback,
                0x0800 | offset,
                "crouched Rifle fallback {loco:?}"
            );
            assert!(
                catalog_filename(crouch_primary).is_some(),
                "crouched Rifle primary 0x{crouch_primary:04x} missing"
            );
            assert_eq!(
                catalog_filename(crouch_fallback),
                Some(expected_file),
                "crouched Rifle fallback 0x{crouch_fallback:04x} should map to standing clip"
            );
        }
    }

    #[test]
    fn looping_and_anim_op_rules() {
        for loco in ALL_LOCOS {
            let expected_loop = !matches!(
                loco,
                HumanLocomotionKind::HitReaction
                    | HumanLocomotionKind::Death
                    | HumanLocomotionKind::MeleeSwing
                    | HumanLocomotionKind::Jump
                    | HumanLocomotionKind::Firing
                    | HumanLocomotionKind::Reload
            );
            assert_eq!(is_looping(loco), expected_loop, "{loco:?}");
            assert_eq!(
                i3d_anim_op_for(loco),
                if expected_loop {
                    I3DANIMOP_LOOP as i32
                } else {
                    I3DANIMOP_ONCE as i32
                }
            );
        }
    }

    #[test]
    fn nominal_speed_and_stride_synced_delta_ms() {
        assert_eq!(nominal_speed_mps(HumanLocomotionKind::Walk), 1.75);
        assert_eq!(nominal_speed_mps(HumanLocomotionKind::Run), 4.35);
        assert_eq!(nominal_speed_mps(HumanLocomotionKind::Back), 1.35);
        assert_eq!(nominal_speed_mps(HumanLocomotionKind::StrafeLeft), 1.65);
        assert_eq!(nominal_speed_mps(HumanLocomotionKind::StrafeRight), 1.65);
        assert_eq!(nominal_speed_mps(HumanLocomotionKind::Idle), 0.0);
        assert_eq!(nominal_speed_mps(HumanLocomotionKind::CarDriver), 0.0);
        assert_eq!(nominal_speed_mps(HumanLocomotionKind::CarPassenger), 0.0);
        assert_eq!(nominal_speed_mps(HumanLocomotionKind::HitReaction), 0.0);
        assert_eq!(nominal_speed_mps(HumanLocomotionKind::Death), 0.0);
        assert_eq!(nominal_speed_mps(HumanLocomotionKind::MeleeSwing), 0.0);

        // Exact nominal speed -> 1.0x scaling.
        assert_eq!(
            stride_synced_delta_ms(20, 1.75, HumanLocomotionKind::Walk),
            20
        );
        assert_eq!(
            stride_synced_delta_ms(20, 4.35, HumanLocomotionKind::Run),
            20
        );
        assert_eq!(
            stride_synced_delta_ms(20, 1.35, HumanLocomotionKind::Back),
            20
        );
        assert_eq!(
            stride_synced_delta_ms(20, 1.65, HumanLocomotionKind::StrafeLeft),
            20
        );
        assert_eq!(
            stride_synced_delta_ms(20, 1.65, HumanLocomotionKind::StrafeRight),
            20
        );

        // Lower clamp 0.55x: 20 * 0.55 = 11.
        assert_eq!(
            stride_synced_delta_ms(20, 0.2, HumanLocomotionKind::Walk),
            11
        );
        // Upper clamp 1.55x: 20 * 1.55 = 31.
        assert_eq!(
            stride_synced_delta_ms(20, 20.0, HumanLocomotionKind::Walk),
            31
        );

        // Minimum 1 ms even for dt_ms = 0 or 1 with slow clamp.
        assert_eq!(
            stride_synced_delta_ms(0, 1.75, HumanLocomotionKind::Walk),
            1
        );
        assert_eq!(stride_synced_delta_ms(1, 0.2, HumanLocomotionKind::Walk), 1);

        // Stationary / non-finite / near-zero speed -> unscaled dt_ms.max(1).
        assert_eq!(
            stride_synced_delta_ms(16, 4.0, HumanLocomotionKind::Idle),
            16
        );
        assert_eq!(stride_synced_delta_ms(0, 4.0, HumanLocomotionKind::Idle), 1);
        assert_eq!(
            stride_synced_delta_ms(16, 0.05, HumanLocomotionKind::Walk),
            16
        );
        assert_eq!(
            stride_synced_delta_ms(16, 0.0, HumanLocomotionKind::Walk),
            16
        );
        assert_eq!(
            stride_synced_delta_ms(16, -2.0, HumanLocomotionKind::Walk),
            16
        );
        assert_eq!(
            stride_synced_delta_ms(16, f32::NAN, HumanLocomotionKind::Walk),
            16
        );
        assert_eq!(
            stride_synced_delta_ms(16, f32::INFINITY, HumanLocomotionKind::Walk),
            16
        );
        assert_eq!(
            stride_synced_delta_ms(u32::MAX, 4.35, HumanLocomotionKind::Run),
            i32::MAX
        );
    }

    #[test]
    fn two_slot_crossfade_and_completion_stops_old_slot() {
        let mut arena = AnimationSetArena::default();
        let idle_set = arena.create();
        let walk_set = arena.create();
        let run_set = arena.create();

        let idle_key = HumanAnimKey::new(HumanWeaponStance::Unarmed, HumanLocomotionKind::Idle);
        let walk_key = HumanAnimKey::new(HumanWeaponStance::Unarmed, HumanLocomotionKind::Walk);
        let run_key = HumanAnimKey::new(HumanWeaponStance::Pistol, HumanLocomotionKind::Run);

        let mut blender = HumanAnimBlender::new();

        // Advance while nothing is active.
        let empty_adv = blender.advance_blend(16);
        assert!(!empty_adv.any_active);
        assert_eq!(empty_adv.bind_slot, None);
        assert_eq!(empty_adv.stop_inactive_slot, None);

        // First transition binds slot 0 immediately at weight 1.0 even when instant == false.
        let cmd = blender.request_transition(idle_key, idle_set, false);
        assert_eq!(
            cmd.bind_slot,
            Some((0, idle_set, 1.0, I3DANIMOP_LOOP as i32))
        );
        assert_eq!(cmd.set_blends, [(0, 1.0), (1, 0.0)]);
        assert_eq!(cmd.stop_inactive_slot, None);
        assert!(cmd.any_active);
        assert_eq!(blender.active_slot, 0);
        assert!(!blender.blending);

        // Requesting the same key + set is a no-op.
        let noop = blender.request_transition(idle_key, idle_set, false);
        assert_eq!(noop.bind_slot, None);
        assert_eq!(noop.stop_inactive_slot, None);
        assert!(noop.any_active);
        assert!(!blender.blending);

        // Cross-fade to walk binds slot 1 at 0.05 and drops slot 0 to 0.95.
        let to_walk = blender.request_transition(walk_key, walk_set, false);
        assert_eq!(
            to_walk.bind_slot,
            Some((1, walk_set, 0.05, I3DANIMOP_LOOP as i32))
        );
        assert_eq!(to_walk.set_blends, [(0, 0.95), (1, 0.05)]);
        assert_eq!(to_walk.stop_inactive_slot, None);
        assert!(to_walk.any_active);
        assert_eq!(blender.active_slot, 1);
        assert_eq!(blender.active_key, Some(walk_key));
        assert_eq!(blender.slot_sets, [Some(idle_set), Some(walk_set)]);
        assert!(blender.blending);

        // Partial advance: 100 ms * 0.0045 = 0.45 -> slot 1 = 0.50, slot 0 = 0.50.
        let mid = blender.advance_blend(100);
        assert_eq!(mid.bind_slot, None);
        assert_eq!(mid.stop_inactive_slot, None);
        assert!(mid.any_active);
        assert!(blender.blending);
        assert!((blender.slot_weights[0] - 0.50).abs() < 1e-5);
        assert!((blender.slot_weights[1] - 0.50).abs() < 1e-5);
        assert!((mid.set_blends[0].1 - 0.50).abs() < 1e-5);
        assert!((mid.set_blends[1].1 - 0.50).abs() < 1e-5);

        // Complete advance: 120 ms * 0.0045 = 0.54 -> 0.50 + 0.54 >= 1.0 -> snap & stop slot 0.
        let done = blender.advance_blend(120);
        assert_eq!(done.bind_slot, None);
        assert_eq!(done.stop_inactive_slot, Some(0));
        assert_eq!(done.set_blends, [(0, 0.0), (1, 1.0)]);
        assert!(done.any_active);
        assert!(!blender.blending);
        assert_eq!(blender.slot_sets, [None, Some(walk_set)]);
        assert_eq!(blender.slot_weights, [0.0, 1.0]);

        // Subsequent advance is a steady-state no-op (does not re-emit stop_inactive_slot).
        let steady = blender.advance_blend(16);
        assert_eq!(steady.stop_inactive_slot, None);
        assert_eq!(steady.set_blends, [(0, 0.0), (1, 1.0)]);
        assert!(steady.any_active);

        // Next cross-fade flips back to slot 0 and later stops slot 1.
        let to_run = blender.request_transition(run_key, run_set, false);
        assert_eq!(
            to_run.bind_slot,
            Some((0, run_set, 0.05, I3DANIMOP_LOOP as i32))
        );
        assert_eq!(to_run.set_blends, [(0, 0.05), (1, 0.95)]);
        assert_eq!(blender.active_slot, 0);
        assert!(blender.blending);

        let done_run = blender.advance_blend(250);
        assert_eq!(done_run.stop_inactive_slot, Some(1));
        assert_eq!(done_run.set_blends, [(0, 1.0), (1, 0.0)]);
        assert_eq!(blender.slot_sets, [Some(run_set), None]);
        assert!(!blender.blending);
    }

    #[test]
    fn instant_transition_and_one_shot_and_reset() {
        let mut arena = AnimationSetArena::default();
        let walk_set = arena.create();
        let hit_set = arena.create();
        let death_set = arena.create();

        let walk_key = HumanAnimKey::new(HumanWeaponStance::Smg, HumanLocomotionKind::Walk);
        let hit_key = HumanAnimKey::new(HumanWeaponStance::Smg, HumanLocomotionKind::HitReaction);
        let death_key = HumanAnimKey::new(HumanWeaponStance::Unarmed, HumanLocomotionKind::Death);

        let mut blender = HumanAnimBlender::new();
        blender.request_transition(walk_key, walk_set, false);
        // Start crossfade onto slot 1 with one-shot HitReaction.
        let hit_cmd = blender.request_transition(hit_key, hit_set, false);
        assert_eq!(
            hit_cmd.bind_slot,
            Some((1, hit_set, 0.05, I3DANIMOP_ONCE as i32))
        );
        assert_eq!(blender.active_slot, 1);
        assert!(blender.blending);

        // Instant transition to Death overrides slot 0 at weight 1.0 and stops slot 1.
        let death_cmd = blender.request_transition(death_key, death_set, true);
        assert_eq!(
            death_cmd.bind_slot,
            Some((0, death_set, 1.0, I3DANIMOP_ONCE as i32))
        );
        assert_eq!(death_cmd.set_blends, [(0, 1.0), (1, 0.0)]);
        assert_eq!(death_cmd.stop_inactive_slot, Some(1));
        assert!(death_cmd.any_active);
        assert_eq!(blender.active_slot, 0);
        assert_eq!(blender.active_key, Some(death_key));
        assert_eq!(blender.slot_sets, [Some(death_set), None]);
        assert!(!blender.blending);

        // Reset clears all slots and state.
        blender.reset();
        assert_eq!(blender, HumanAnimBlender::new());
    }

    #[test]
    fn rapid_transition_while_blending_retains_heavier_slot() {
        let mut arena = AnimationSetArena::default();
        let idle_set = arena.create();
        let walk_set = arena.create();
        let run_set = arena.create();

        let idle_key = HumanAnimKey::new(HumanWeaponStance::Unarmed, HumanLocomotionKind::Idle);
        let walk_key = HumanAnimKey::new(HumanWeaponStance::Unarmed, HumanLocomotionKind::Walk);
        let run_key = HumanAnimKey::new(HumanWeaponStance::Unarmed, HumanLocomotionKind::Run);

        let mut blender = HumanAnimBlender::new();
        blender.request_transition(idle_key, idle_set, false);
        // Start blending idle (slot 0, weight 0.95) -> walk (slot 1, weight 0.05).
        blender.request_transition(walk_key, walk_set, false);
        assert_eq!(blender.slot_sets, [Some(idle_set), Some(walk_set)]);
        assert!(blender.slot_weights[0] > blender.slot_weights[1]);

        // Immediately request run while slot 0 still dominates: slot 0 (idle) is retained,
        // and low-weight slot 1 (walk) is overwritten with run.
        let to_run = blender.request_transition(run_key, run_set, false);
        assert_eq!(
            to_run.bind_slot,
            Some((1, run_set, CROSSFADE_INCOMING_WEIGHT, I3DANIMOP_LOOP as i32))
        );
        assert_eq!(blender.slot_sets, [Some(idle_set), Some(run_set)]);
        assert_eq!(blender.active_slot, 1);
    }

    #[test]
    fn cache_lookup_fallback_and_zero_leak_cleanup() {
        let mut arena = AnimationSetArena::default();
        let idle_unarmed = arena.create();
        let walk_pistol = arena.create();

        let mut cache = HumanAnimSetCache::new();
        assert!(cache.is_empty());
        assert_eq!(cache.len(), 0);
        assert_eq!(cache.get(0x0001), None);

        // Insert loaded + negative cache entries and verify deterministic order.
        assert_eq!(cache.insert(0x0201, None), None);
        assert_eq!(cache.insert(0x0001, Some(idle_unarmed)), None);
        assert!(cache.contains_code(0x0201));
        assert_eq!(cache.get(0x0201), Some(None));
        assert_eq!(cache.get(0x0001), Some(Some(idle_unarmed)));

        // Resolve pistol idle: primary 0x0201 is negatively cached, so it falls
        // back to 0x0001 without invoking the loader at all.
        let mut load_calls = Vec::new();
        let resolved = cache.resolve_with(
            HumanAnimKey::new(HumanWeaponStance::Pistol, HumanLocomotionKind::Idle),
            |code| {
                load_calls.push(code);
                None
            },
        );
        assert_eq!(resolved, Some(idle_unarmed));
        assert!(load_calls.is_empty());

        // Resolve pistol walk: primary 0x0206 loads on first call, cached on second.
        let resolved_walk = cache.resolve_with(
            HumanAnimKey::new(HumanWeaponStance::Pistol, HumanLocomotionKind::Walk),
            |code| {
                load_calls.push(code);
                (code == 0x0206).then_some(walk_pistol)
            },
        );
        assert_eq!(resolved_walk, Some(walk_pistol));
        assert_eq!(load_calls, vec![0x0206]);

        let resolved_walk_again = cache.resolve_with(
            HumanAnimKey::new(HumanWeaponStance::Pistol, HumanLocomotionKind::Walk),
            |code| {
                load_calls.push(code);
                None
            },
        );
        assert_eq!(resolved_walk_again, Some(walk_pistol));
        assert_eq!(load_calls, vec![0x0206]);

        // Deterministic loaded key iteration for teardown release.
        let loaded: Vec<AnimationSetKey> = cache.all_loaded_keys().collect();
        assert_eq!(loaded, vec![idle_unarmed, walk_pistol]);

        // Release every loaded key through AnimationSetArena to prove zero leaks.
        for key in cache.drain_loaded_keys() {
            assert_eq!(arena.release(key), Ok(0));
        }
        assert!(cache.is_empty());
        assert!(arena.get(idle_unarmed).is_err());
        assert!(arena.get(walk_pistol).is_err());
    }

    #[test]
    fn death_anim_id_for_hit_returns_12_distinct_authentic_catalog_clips() {
        use crate::combat_gameplay::HitZone;

        let zones = [HitZone::Head, HitZone::Body, HitZone::Legs];
        let mut seen = Vec::new();
        for crouching in [false, true] {
            for zone in zones {
                for from_front in [true, false] {
                    let code = death_anim_id_for_hit(zone, crouching, from_front);
                    let name = catalog_filename(code).unwrap_or_else(|| {
                        panic!("death clip 0x{code:04x} missing from ORIGINAL_ANIMATION_CATALOG")
                    });
                    let name_str = std::str::from_utf8(name).unwrap();
                    assert!(
                        name_str.starts_with("smrt "),
                        "expected smrt* death clip for ({zone:?}, crouch={crouching}, front={from_front}), got {name_str}"
                    );
                    assert!(
                        !seen.contains(&code),
                        "duplicate death clip 0x{code:04x} ({name_str}) for ({zone:?}, crouch={crouching}, front={from_front})"
                    );
                    seen.push(code);
                }
            }
        }
        assert_eq!(seen.len(), 12);

        // Spot-check key authentic Mafia 1 directional death mappings.
        assert_eq!(
            catalog_filename(death_anim_id_for_hit(HitZone::Head, false, true)),
            Some(b"smrt stoj hlava zepredu.I3D".as_slice())
        );
        assert_eq!(
            catalog_filename(death_anim_id_for_hit(HitZone::Head, false, false)),
            Some(b"smrt stoj hlava zezadu.i3d".as_slice())
        );
        assert_eq!(
            catalog_filename(death_anim_id_for_hit(HitZone::Body, false, true)),
            Some(b"smrt stoj bricho A.i3d".as_slice())
        );
        assert_eq!(
            catalog_filename(death_anim_id_for_hit(HitZone::Body, false, false)),
            Some(b"smrt stoj zada A.I3D".as_slice())
        );
        assert_eq!(
            catalog_filename(death_anim_id_for_hit(HitZone::Legs, false, true)),
            Some(b"smrt pad dozadu.I3D".as_slice())
        );
        assert_eq!(
            catalog_filename(death_anim_id_for_hit(HitZone::Head, true, true)),
            Some(b"smrt drep hlava zepredu.I3D".as_slice())
        );
    }

    #[test]
    fn melee_block_intent_and_kryt_clip_selection() {
        let intent: HumanLocomotionIntent = HumanLocomotionIntent::MeleeBlock;
        assert_eq!(intent, HumanLocomotionKind::MeleeBlock);
        assert!(is_looping(intent));
        assert_eq!(i3d_anim_op_for(intent), I3DANIMOP_LOOP as i32);
        assert_eq!(nominal_speed_mps(intent), 0.0);

        let (primary, fallback) =
            catalog_codes_for(HumanAnimKey::new(HumanWeaponStance::Unarmed, intent));
        assert_eq!((primary, fallback), (0x00bf, 0x00ae));
        assert!(catalog_filename(primary).is_some());
        assert!(catalog_filename(fallback).is_some());

        // Authentic Mafia 1 `kryt` guard clip filenames per melee weapon.
        assert_eq!(melee_block_clip_name(None), "boj HPT box kryt.i3d");
        assert_eq!(
            melee_block_clip_name(Some(crate::combat_gameplay::GAMEITEM_KNUCKLEDUSTER)),
            "boj HPT box kryt.i3d"
        );
        assert_eq!(
            melee_block_clip_name(Some(crate::combat_gameplay::GAMEITEM_BASEBALL_BAT)),
            "boj HPT basb kryt.i3d"
        );
        assert_eq!(
            melee_block_clip_name(Some(crate::combat_gameplay::GAMEITEM_CROWBAR)),
            "boj HPT basb kryt.i3d"
        );
        assert_eq!(
            melee_block_clip_name(Some(crate::combat_gameplay::GAMEITEM_KNIFE)),
            "boj HPT nuz kryt.i3d"
        );
    }
}
