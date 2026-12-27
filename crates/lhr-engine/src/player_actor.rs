//! Constructor-only C_player ownership. Game08398317... ctor58f170,
//! destructor58f220; deleting wrapper58f200. No Player GameInit/control policy.
//! PLAYER_LOCKCONTROLS (mafia-re 113b5b6 game/mission/C_program.cpp:4172)
//! LockControls GAME 0x595f00 stores its bool here; Do_Breath stays DEFERRED
//! (needs player animation/breath owner, no new RVAs). The navigation point
//! (SetPlayerNaviPoint GAME 0x58f160) and the fade words (FadeReset GAME
//! 0x5961b0 with the SetAlpha GAME 0x595e10 call DEFERRED) are staged here.
//! Follow-up slice (mafia-re fe7e746): small C_player getters, guards and
//! flag transitions below; scene/device effects stay with their owners.
#![forbid(unsafe_code)]
use crate::frame_sound::SoundKey;
use crate::frame_transform::FrameKey;
use crate::human_actor::{
    EmptyHumanCollection, FireActionTable, HumanSeed, HumanState, HUMAN_SEAT_NONE, ITEMF_SCOPE,
    WEAPON_KIND_FISTS, WEAPON_KIND_THROWN,
};
use crate::indicators::{INDF_AMMO, INDF_CAR_DAMAGE, INDF_CROSSHAIR};
use crate::script_scheduler::{ActorReferenceId, FrameReferenceId};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PlayerSeed {
    pub human: HumanSeed,
    pub allocator_tag: u8,
}

/// Packed C_player save payload after the human base (mafia-re fe7e746
/// game/actors/C_player.h:18-33): version, controls, turn words, fade
/// pair, recoil, aim time and three flag bytes.
pub const PLAYER_SAVEGAME_BYTES: usize = 0x22;
/// Aim hold written by ShootDeAimed (mafia-re fe7e746
/// game/actors/C_player.cpp:1517-1530).
pub const SHOOT_AIM_TIME: i32 = 3000;
/// HUD car-damage display duration written by `C_player::SetCarDamage`
/// (GAME `0x595c30`, mafia-re `c894500` `game/actors/C_player.cpp:1728`).
pub const CAR_DAMAGE_TIME: i32 = 3000;
/// Camera FOV written by `C_player::SetSniperMode(true)`
/// (GAME `0x595440`, mafia-re `c894500` `game/actors/C_player.cpp:1615`).
pub const SNIPER_CAMERA_FOV: f32 = 0.12;
/// Hand child-frame names scaled in order by `C_player::SetBoxer`
/// (GAME `0x596090`, mafia-re `c894500` `game/actors/C_player.cpp:1900-1911`).
pub const BOXER_HAND_NAMES: [&[u8]; 2] = [b"r_hand", b"l_hand"];
/// Console text id base added to the item id by ShowWeaponName (mafia-re
/// fe7e746 game/actors/C_player.cpp:1749-1762).
pub const WEAPON_TEXT_BASE: u32 = 0xce4;

/// Minimal driven-car projection for UpdateControls: whether the entered
/// vehicle is a car and which seat the player took (0 drives).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DrivenCarRef {
    /// True only for a vehicle of car type (native ACTOR_CAR check).
    pub is_car: bool,
    /// Seat the player took; 0 drives (native `!seat`).
    pub seat: i32,
}
/// The `C_player` class statics (process globals, not per-player members):
/// the navigation point and the card-damage HUD latch. One owner per
/// process; the mission session holds it like its other process globals,
/// because `C_game::Init` writes both before any player is selected.
/// Default is the zeroed static storage (NULL, false).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct PlayerStatics {
    /// Card-damage HUD latch (mafia-re 113b5b6 game/actors/C_player.h:86-87:
    /// static bool can_car_damage, GLOBAL GAME 0x6478b0, cleared by
    /// C_game::Init at 0x5a09c6 and set by the script's CARDAMAGEVISIBLE
    /// through SetCanCarDamage). The HUD consumer stays DEFERRED.
    can_car_damage: bool,
    /// Navigation-point frame (mafia-re 113b5b6 game/actors/C_player.h:89:
    /// static I3D_frame *navi_frame, a frame or NULL, GLOBAL GAME 0x6478b4),
    /// written by SetPlayerNaviPoint. The compass consumer stays DEFERRED.
    navi_frame: Option<FrameReferenceId>,
}
impl PlayerStatics {
    /// GAME 0x47b860 (RVA 0x7b860) C_player::SetCanCarDamage (mafia-re
    /// 113b5b6 game/actors/C_player.h:92-96): store the card-damage HUD
    /// latch.
    pub fn set_can_car_damage(&mut self, on: bool) {
        self.can_car_damage = on;
    }
    /// Card-damage HUD latch staged by SetCanCarDamage, cleared at start.
    pub fn can_car_damage(&self) -> bool {
        self.can_car_damage
    }
    /// GAME 0x58f160 (RVA 0x18f160) SetPlayerNaviPoint (mafia-re 113b5b6
    /// game/actors/C_player.cpp:16-19): store the navigation point, None for
    /// NULL. `C_game::Init` calls it with NULL at 0x5a09c1; the compass
    /// setter stays DEFERRED.
    pub fn set_player_navi_point(&mut self, frame: Option<FrameReferenceId>) {
        self.navi_frame = frame;
    }
    /// Navigation point staged by SetPlayerNaviPoint, None for NULL.
    pub fn navi_frame(&self) -> Option<FrameReferenceId> {
        self.navi_frame
    }
}

/// Live session runtime fields established by `C_player::GameInit`
/// (GAME `0x594060`, mafia-re `c894500` `game/actors/C_player.cpp:1174-1207`)
/// and torn down by `C_player::GameDone` (GAME `0x594180`).
#[derive(Debug, Default)]
pub struct PlayerGameInitRuntime {
    pub primary_controls: u32,
    pub turn_last: f32,
    pub turn_idle: f32,
    pub turn_pending: f32,
    pub use_timer: u32,
    pub alpha_base: Option<FrameKey>,
    pub alpha_objects: Vec<FrameKey>,
    pub horn: bool,
    pub always_run: bool,
    pub manual_gearing: bool,
    pub side_step_state: u32,
    pub side_step_time: u32,
    pub car_free_look: bool,
    pub horn_sound: Option<SoundKey>,
    pub horn_time: u32,
    pub game_init_entered: bool,
}

/// Staged inputs for `C_player::IndicatorSetAimed` (GAME `0x5952f0`,
/// mafia-re `c894500` `game/actors/C_player.cpp:1552-1571`).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct IndicatorAimedContext {
    pub weapon_kind: u32,
    pub camera_is_sniper: bool,
    pub carrying_box: bool,
    pub carrying_dead_body: bool,
    pub car_is_car: bool,
    pub seat: i32,
    pub using_car_is_car: bool,
}

/// Host callbacks for `C_player::SetBoxer` (GAME `0x596090`, mafia-re
/// `c894500` `game/actors/C_player.cpp:1890-1912`).
pub trait BoxerHandFrameHost {
    fn find_child_frame(&mut self, name: &[u8]) -> Option<FrameKey>;
    fn set_scale(&mut self, frame: FrameKey, scale: [f32; 3]);
    fn update(&mut self, frame: FrameKey);
}

/// Renderer, camera, and frame effects requested when
/// `C_player::SetSniperMode(false)` (GAME `0x595440`, mafia-re `c894500`
/// `game/actors/C_player.cpp:1593-1606`) exits sniper mode.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SniperModeOffEffects {
    pub restore_w_buffer: bool,
    pub disable_camera_sniper_mode: bool,
    pub frame_visible: Option<bool>,
}

/// Staged inputs for full `C_player::SetSniperMode(bool)` (GAME `0x595440`,
/// mafia-re `c894500` `game/actors/C_player.cpp:1592-1626`).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct SniperModeContext {
    pub camera_is_sniper: bool,
    pub has_frame: bool,
    pub camera_is_inside_view: bool,
    pub in_car: bool,
    pub weapon_flags: u32,
}

/// Renderer, camera, frame, and aim effects emitted by
/// `C_player::SetSniperMode(bool)` (GAME `0x595440`, mafia-re `c894500`
/// `game/actors/C_player.cpp:1592-1626`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SniperModeEffects {
    pub w_buffer: bool,
    pub camera_sniper_mode: bool,
    pub sniper_fov: Option<f32>,
    pub frame_visible: Option<bool>,
    pub entered_aimed: bool,
    pub fire_action: Option<FireActionTable>,
    pub fire_step: Option<i32>,
}

/// Default `C_player::use_timer` reset interval from `C_player::GameInit`
/// (GAME `0x594060`, `C_player.cpp:1193`: `use_timer.Reset(536)`).
pub const PLAYER_USE_TIMER_RESET_MS: u32 = 536;
/// Default `C_player::primary_controls` bitmask from `C_player::GameInit`
/// (GAME `0x594060`, `C_player.cpp:1176`: `primary_controls = 0xffff`).
pub const PLAYER_PRIMARY_CONTROLS_ALL: u32 = 0xffff;

#[derive(Debug)]
pub struct PlayerState {
    pub(crate) constructor_words: [u32; 2],
    pub(crate) collection: EmptyHumanCollection,
    /// Live session handles and runtime state owned across `GameInit`..`GameDone`.
    pub runtime: PlayerGameInitRuntime,
    controls_locked: bool,
    /// The player's alpha and the one it fades to (mafia-re 113b5b6
    /// game/actors/C_player.h:67-70: 0xab8 fade_alpha and 0xabc fade_target,
    /// 1 from C_game::Init and FadeReset). HUMAN_RESET changes only fade_alpha
    /// before applying SetAlpha to the live visual objects. Starts at the
    /// fully-visible unit pair (working deterministic
    /// default: the C_player constructor at GAME 0x58f170 is an unowned
    /// STUB, so no original default is evidenced on this path).
    fade_alpha: f32,
    fade_target: f32,
    /// Shot recoil staged by ShootDeAimed (mafia-re fe7e746
    /// game/actors/C_player.h:133-135: 0xad0, decayed by AI, 0 from GameInit).
    recoil: f32,
    /// Time the weapon stays aimed after a shot or strike (mafia-re fe7e746
    /// game/actors/C_player.h:136-138: 0xad4, 3000 from ShootDeAimed, 0 from
    /// GameInit; the AI countdown stays DEFERRED).
    aim_time: i32,
    /// Struck car whose damage the HUD shows (mafia-re fe7e746
    /// game/actors/C_player.h:177-180: 0xadc time, 0xae0 car). Keep the
    /// actor's incarnation so a replacement never inherits a running bar.
    car_damage_time: i32,
    damage_car: Option<ActorReferenceId>,
    /// Footstep horn sound played by AI_walk (mafia-re fe7e746
    /// game/actors/C_player.h:173-176: 0xaf8, NULL from GameInit; opaque
    /// native identity; stop/release stays with the sound owner).
    horn_sound: Option<u32>,
    /// Weapon whose name ShowWeaponName displayed last (mafia-re fe7e746
    /// game/actors/C_player.h:162-164: 0xaf0, -1 from GameInit; the console
    /// write stays with the HUD owner).
    shown_weapon: i32,
}
impl PlayerState {
    pub(crate) fn construct(allocator_tag: u8, human: &mut HumanState) -> Self {
        for component in 2..=5 {
            human.properties.set_component_bits(component, 0x4220_0000);
        }
        human.properties.set_component_bits(1, 0x4348_0000);
        human.properties.set_component_bits(10, 0x3f80_0000);
        human.voice_index = 3;
        Self {
            constructor_words: [0, 200],
            collection: EmptyHumanCollection::construct(allocator_tag),
            runtime: PlayerGameInitRuntime::default(),
            controls_locked: false,
            fade_alpha: 1.0,
            fade_target: 1.0,
            recoil: 0.0,
            aim_time: 0,
            car_damage_time: -1,
            damage_car: None,
            horn_sound: None,
            shown_weapon: -1,
        }
    }
    pub fn constructor_words(&self) -> &[u32; 2] {
        &self.constructor_words
    }
    pub fn allocator_tag(&self) -> u8 {
        self.collection.allocator_tag
    }
    /// Original C_player lock word for PLAYER_LOCKCONTROLS.
    pub fn controls_locked(&self) -> bool {
        self.controls_locked
    }
    /// Original LockControls(bool) store; Do_Breath is not run here.
    pub fn set_controls_locked(&mut self, locked: bool) {
        self.controls_locked = locked;
    }
    /// GAME 0x5961b0 (RVA 0x1961b0) C_player::FadeReset (mafia-re 113b5b6
    /// game/actors/C_player.cpp:59-64): restore fade_alpha and fade_target to
    /// 1.0 (fully visible). The trailing SetAlpha(fade_alpha) call (GAME
    /// 0x595e10) stays with the frame/alpha owner (DEFERRED) with an explicit
    /// marker; no alpha effect happens here.
    pub fn apply_fade_reset(&mut self) {
        self.fade_alpha = 1.0;
        self.fade_target = 1.0;
    }
    /// Inline SetFadeAlpha in ResetActions preserves the fade target.
    /// mafia-re 2a0d9f5 game/actors/C_player.h:175-179.
    pub(crate) fn set_fade_alpha(&mut self, alpha: f32) {
        self.fade_alpha = alpha;
    }
    /// GAME 0x595440 (RVA 0x195440) `C_player::SetSniperMode` (mafia-re
    /// `c894500` `game/actors/C_player.cpp:1592-1626`): toggles sniper mode on
    /// or off. Turning off requires the camera to be in `CAMERA_CP_SNIPER`,
    /// restores the w-buffer, clears `human.sniper_mode`, leaves camera sniper
    /// mode, and updates frame visibility (`!inside_view`). Turning on
    /// requires a non-sniper camera, player on foot (`!in_car`), and a scoped
    /// right-hand weapon (`weapon_flags & ITEMF_SCOPE != 0`); sets
    /// `RS_WBUFFER`, sets `human.sniper_mode`, sets camera sniper mode and FOV
    /// `0.12`, updates frame visibility, and enters aimed state
    /// (`_fire_action_aimed_`, `fire_step = 0`) when not already aimed.
    pub fn set_sniper_mode(
        on: bool,
        human: &mut HumanState,
        ctx: SniperModeContext,
    ) -> Option<SniperModeEffects> {
        if !on {
            let off = Self::set_sniper_mode_off(
                human,
                ctx.camera_is_sniper,
                ctx.has_frame,
                ctx.camera_is_inside_view,
            )?;
            return Some(SniperModeEffects {
                w_buffer: off.restore_w_buffer,
                camera_sniper_mode: !off.disable_camera_sniper_mode,
                sniper_fov: None,
                frame_visible: off.frame_visible,
                entered_aimed: false,
                fire_action: None,
                fire_step: None,
            });
        }
        if ctx.camera_is_sniper || ctx.in_car || (ctx.weapon_flags & ITEMF_SCOPE) == 0 {
            return None;
        }
        human.set_sniper_mode(true);
        let entered_aimed = !human.aimed();
        if entered_aimed {
            human.apply_do_aimed(true);
        }
        Some(SniperModeEffects {
            w_buffer: true,
            camera_sniper_mode: true,
            sniper_fov: Some(SNIPER_CAMERA_FOV),
            frame_visible: ctx.has_frame.then_some(!ctx.camera_is_inside_view),
            entered_aimed,
            fire_action: entered_aimed.then_some(FireActionTable::Aimed),
            fire_step: entered_aimed.then_some(0),
        })
    }

    /// GAME 0x595e10 (RVA 0x195e10) `C_player::SetAlpha` (mafia-re `c894500`
    /// `game/actors/C_player.cpp:1804-1811`): applies `alpha` via
    /// `SetTransparency(alpha)` to `runtime.alpha_base` (if present) and then
    /// to each entry in `runtime.alpha_objects` from back to front
    /// (`for (int i = alpha_objects.size(); i--;)`).
    pub fn set_alpha(&self, alpha: f32, mut set_transparency: impl FnMut(FrameKey, f32)) {
        if let Some(base) = self.runtime.alpha_base {
            set_transparency(base, alpha);
        }
        for &object in self.runtime.alpha_objects.iter().rev() {
            set_transparency(object, alpha);
        }
    }

    /// GAME 0x595c30 (RVA 0x195c30) `C_player::SetCarDamage` (mafia-re
    /// `c894500` `game/actors/C_player.cpp:1722-1731`): when `car` is non-null
    /// (`Some(id)` with `id != 0`) and `show_damage` (`car->IsShowDamage()`)
    /// is true, latches `damage_car`, sets `car_damage_time = 3000`, and adds
    /// `INDF_CAR_DAMAGE` to `indicator_flags`. Returns `true` when latched.
    pub fn set_car_damage(
        &mut self,
        car: Option<u32>,
        show_damage: bool,
        indicator_flags: &mut u32,
    ) -> bool {
        let Some(id) = car.filter(|&id| id != 0 && show_damage) else {
            return false;
        };
        self.watch_struck_car(ActorReferenceId::from_existing(id));
        *indicator_flags |= INDF_CAR_DAMAGE;
        true
    }

    /// Watched car id staged by [`Self::set_car_damage`], if any.
    pub fn damage_car(&self) -> Option<u32> {
        self.damage_car.map(ActorReferenceId::identity)
    }

    pub(crate) fn watch_struck_car(&mut self, car: ActorReferenceId) {
        self.damage_car = Some(car);
        self.car_damage_time = CAR_DAMAGE_TIME;
    }

    pub(crate) fn watched_car(&self) -> Option<ActorReferenceId> {
        self.damage_car.filter(|_| self.car_damage_time > 0)
    }

    pub(crate) fn clear_watched_car(&mut self) {
        self.car_damage_time = -1;
        self.damage_car = None;
    }

    /// The caller refreshes the HUD first, even on the last tick.
    /// mafia-re 2a0d9f5 game/actors/C_player.cpp:1014-1029.
    pub(crate) fn advance_car_damage_time(&mut self, elapsed_ms: u32) -> bool {
        self.car_damage_time = self.car_damage_time.wrapping_sub(elapsed_ms as i32);
        if self.car_damage_time > 0 {
            return false;
        }
        self.clear_watched_car();
        true
    }

    /// Remaining HUD car-damage time in ms staged by [`Self::set_car_damage`].
    pub fn car_damage_time(&self) -> i32 {
        self.car_damage_time
    }
    /// Player alpha staged by FadeReset (1.0 fully visible).
    pub fn fade_alpha(&self) -> f32 {
        self.fade_alpha
    }
    /// Fade target staged by FadeReset (1.0 fully visible).
    pub fn fade_target(&self) -> f32 {
        self.fade_target
    }
    /// Current shot recoil staged by ShootDeAimed.
    pub fn recoil(&self) -> f32 {
        self.recoil
    }
    /// Time the weapon stays aimed.
    pub fn aim_time(&self) -> i32 {
        self.aim_time
    }
    /// GAME 0x58f2e0 (RVA 0x18f2e0) C_player::SaveGameGetSize (mafia-re
    /// fe7e746 game/actors/C_player.cpp:111-116): the human base size plus
    /// the packed player payload, 0x22 bytes (mafia-re fe7e746
    /// game/actors/C_player.h:18-33).
    pub fn savegame_size(base_size: usize) -> usize {
        base_size + PLAYER_SAVEGAME_BYTES
    }
    /// GAME 0x594180 (RVA 0x194180) C_player::GameDone horn shutdown
    /// (mafia-re fe7e746 game/actors/C_player.cpp:1190-1200): hands the
    /// horn sound out and clears the slot. The caller (sound owner) stops
    /// it and releases it in that order; the C_human::GameDone call stays
    /// DEFERRED with the human owner.
    pub fn take_horn_sound_for_shutdown(&mut self) -> Option<u32> {
        self.horn_sound.take()
    }
    /// GAME 0x5941c0 (RVA 0x1941c0) C_player::Collision lock guard
    /// (mafia-re fe7e746 game/actors/C_player.cpp:1203-1210): while the
    /// controls are locked the hit lands only where the police predicate
    /// allows it; otherwise the human base handles it (DEFERRED).
    pub fn collision_blocked_by_lock(controls_locked: bool, police_permits_hit: bool) -> bool {
        controls_locked && !police_permits_hit
    }
    /// GAME 0x594210 (RVA 0x194210) C_player::Hit lives projection
    /// (mafia-re fe7e746 game/actors/C_player.cpp:1214-1230): energy as a
    /// percent of the maximum, forced to at least 1 while alive. Requires
    /// `max_energy > 0` (200.0 from GameInit). The sniper-mode exit and the
    /// HUD follow stay with the mission/HUD owners (DEFERRED).
    pub fn player_hit_lives(energy: f32, max_energy: f32, alive: bool) -> u32 {
        let lives = (energy / max_energy * 100.0) as i32;
        if alive && lives < 1 {
            1
        } else {
            lives as u32
        }
    }
    /// GAME 0x5942c0 (RVA 0x1942c0) C_player::UpdateControls (mafia-re
    /// fe7e746 game/actors/C_player.cpp:1233-1238): steering linearity
    /// applies only while the game runs and the player sits in a driven
    /// car (seat 0). The SetSteeringLinearity write stays with the
    /// car/settings owners (DEFERRED).
    pub fn should_apply_steering_linearity(
        game_initialized: bool,
        car: Option<DrivenCarRef>,
    ) -> bool {
        match car {
            Some(current) => game_initialized && current.is_car && current.seat == 0,
            None => false,
        }
    }
    /// GAME 0x595390 (RVA 0x195390) C_player::ShootDeAimed recoil core
    /// (mafia-re fe7e746 game/actors/C_player.cpp:1517-1530): the shot
    /// adds the weapon recoil (a tenth in sniper mode) and resamples
    /// through one uniform draw on overflow past 1.0. `rng_unit` is that
    /// single [0, 1] sample, consumed only on overflow. The aim hold,
    /// HUD accuracy, camera recoil and fire event stay DEFERRED.
    pub fn shoot_recoil_next(
        recoil: f32,
        weapon_recoil: f32,
        sniper_mode: bool,
        rng_unit: f32,
    ) -> f32 {
        let mut next = recoil
            + if sniper_mode {
                weapon_recoil * 0.1
            } else {
                weapon_recoil
            };
        if next > 1.0 {
            next = rng_unit * 0.2 + 0.8;
        }
        next
    }
    /// HUD accuracy from the recoil (ShootDeAimed tail): `recoil * 3 + 1`.
    pub fn shoot_accuracy(recoil: f32) -> f32 {
        recoil * 3.0 + 1.0
    }
    /// Applies the ShootDeAimed recoil core: holds the aim for
    /// SHOOT_AIM_TIME and stages the new recoil.
    pub fn apply_shoot_recoil(&mut self, weapon_recoil: f32, sniper_mode: bool, rng_unit: f32) {
        self.aim_time = SHOOT_AIM_TIME;
        self.recoil = Self::shoot_recoil_next(self.recoil, weapon_recoil, sniper_mode, rng_unit);
    }
    /// GAME 0x595c60 (RVA 0x195c60) C_player::InvalidateCarDamage
    /// (mafia-re fe7e746 game/actors/C_player.cpp:1671-1681): forgets the
    /// struck car when it is gone. Returns the HUD-bar hide flag for the
    /// HUD owner only when a watched car matched (`None` changes nothing);
    /// `driving_car_type_is_car` must be true only while the player
    /// currently drives a car.
    pub fn invalidate_car_damage(
        &mut self,
        car: u32,
        driving_car_type_is_car: bool,
    ) -> Option<bool> {
        if car != 0 && self.damage_car() == Some(car) {
            self.clear_watched_car();
            Some(!driving_car_type_is_car)
        } else {
            None
        }
    }
    /// GAME 0x596090 (RVA 0x196090) `C_player::SetBoxer` (mafia-re `c894500`
    /// `game/actors/C_player.cpp:1890-1912`): looks up child frames `"r_hand"`
    /// then `"l_hand"` (`ENUMF_ALL`), sets their scale to `(2.0, 2.0, 2.0)`
    /// when `on` is true or `(1.0, 1.0, 1.0)` when `on` is false, and calls
    /// `Update()` on each found frame. Returns the count of scaled hand frames.
    pub fn set_boxer(on: bool, host: &mut impl BoxerHandFrameHost) -> usize {
        let scale = if on { [2.0, 2.0, 2.0] } else { [1.0, 1.0, 1.0] };
        let mut updated = 0usize;
        for name in BOXER_HAND_NAMES {
            if let Some(frm) = host.find_child_frame(name) {
                host.set_scale(frm, scale);
                host.update(frm);
                updated += 1;
            }
        }
        updated
    }
    /// GAME 0x595e70 (RVA 0x195e70) C_player::ShowWeaponName (mafia-re
    /// fe7e746 game/actors/C_player.cpp:1749-1762): reports the console
    /// text id once per weapon. `None` means no console update (same
    /// weapon, or an empty hand in a driven car that holds an item); the
    /// console write stays with the HUD owner.
    pub fn poll_weapon_name(
        &mut self,
        current_item: i32,
        right_hand_id: u32,
        car_item_id: u32,
        in_driven_car: bool,
    ) -> Option<u32> {
        if current_item == self.shown_weapon {
            return None;
        }
        self.shown_weapon = current_item;
        if in_driven_car && right_hand_id == 0 && car_item_id != 0 {
            None
        } else {
            Some((current_item as u32).wrapping_add(WEAPON_TEXT_BASE))
        }
    }

    /// GAME `0x594060` (RVA `0x194060`) `C_player::GameInit` prefix before
    /// `C_human::GameInit()` (mafia-re `c894500` `game/actors/C_player.cpp:1174-1201`):
    /// initializes player controls, turn accumulators, flags, HUD latches,
    /// `use_timer = 536`, `fade_alpha = 1.0`, `alpha_base`, and clears
    /// `alpha_objects`.
    pub fn apply_game_init_pre_human(&mut self, alpha_base: Option<FrameKey>) {
        self.runtime.primary_controls = PLAYER_PRIMARY_CONTROLS_ALL;
        self.runtime.turn_last = 0.0;
        self.runtime.turn_pending = 0.0;
        self.runtime.turn_idle = 0.0;
        self.runtime.always_run = true;
        self.runtime.horn = false;
        self.recoil = 0.0;
        self.aim_time = 0;
        self.controls_locked = false;
        self.car_damage_time = -1;
        self.damage_car = None;
        self.runtime.side_step_state = 0;
        self.runtime.side_step_time = 0;
        self.shown_weapon = -1;
        self.runtime.car_free_look = false;
        self.runtime.manual_gearing = false;
        self.runtime.use_timer = PLAYER_USE_TIMER_RESET_MS;
        self.fade_alpha = 1.0;
        self.runtime.alpha_base = alpha_base;
        self.runtime.alpha_objects.clear();
        self.runtime.game_init_entered = true;
    }

    /// GAME `0x594060` (RVA `0x194060`) `C_player::GameInit` tail after
    /// `C_human::GameInit()` (mafia-re `c894500` `game/actors/C_player.cpp:1203-1206`):
    /// clears `horn_sound` and `horn_time`. Callers with the paired `HumanState`
    /// also set `human.inventory_mut().set_messages(true)` and
    /// `human.set_idle_anims(true)` (or use [`Self::apply_game_init_post_human_with_human`]).
    pub fn apply_game_init_post_human(&mut self) {
        self.runtime.horn_sound = None;
        self.horn_sound = None;
        self.runtime.horn_time = 0;
    }

    /// Complete `C_player::GameInit` tail (`C_player.cpp:1203-1206`) applying
    /// both player-owned horn resets and the inherited `HumanState` writes
    /// (`inventory.SetMessages(true)` and `idle_anims = true`).
    pub fn apply_game_init_post_human_with_human(&mut self, human: &mut HumanState) {
        human.inventory_mut().set_messages(true);
        self.apply_game_init_post_human();
        human.set_idle_anims(true);
    }

    /// Whether this player holds any live `GameInit` runtime handle or latch.
    pub fn holds_game_init_state(&self) -> bool {
        self.runtime.game_init_entered
            || self.runtime.alpha_base.is_some()
            || !self.runtime.alpha_objects.is_empty()
            || self.runtime.horn_sound.is_some()
            || self.horn_sound.is_some()
    }

    /// GAME `0x595cb0` (RVA `0x195cb0`) `C_player::AddAlphaObject` / `cbAlpha`
    /// (`0x595cf0`, mafia-re `c894500` `game/actors/C_player.cpp:1748-1776`):
    /// appends `object` to `runtime.alpha_objects` if not already listed.
    /// Returns `true` when `fade_alpha < 1.0`, signalling the caller to apply
    /// `SetAlpha(self.fade_alpha())`.
    pub fn add_alpha_object(&mut self, object: FrameKey) -> bool {
        let already_present = self
            .runtime
            .alpha_objects
            .iter()
            .rev()
            .any(|&f| f == object);
        if !already_present {
            self.runtime.alpha_objects.push(object);
        }
        self.fade_alpha < 1.0
    }

    /// Batch form of [`Self::add_alpha_object`] for a frame hierarchy's
    /// `I3D_VISUAL_OBJECT` frames. Returns `true` when `fade_alpha < 1.0`.
    pub fn add_alpha_objects<I: IntoIterator<Item = FrameKey>>(&mut self, objects: I) -> bool {
        for object in objects {
            let _ = self.add_alpha_object(object);
        }
        self.fade_alpha < 1.0
    }

    /// GAME `0x595d70` (RVA `0x195d70`) `C_player::DelAlphaObject` /
    /// `cbDelAlpha` (`0x595d90`, mafia-re `c894500`
    /// `game/actors/C_player.cpp:1780-1801`): removes `object` from
    /// `runtime.alpha_objects` using the native reverse scan + swap-with-back
    /// pop. Returns `true` if removed.
    pub fn del_alpha_object(&mut self, object: FrameKey) -> bool {
        for index in (0..self.runtime.alpha_objects.len()).rev() {
            if self.runtime.alpha_objects[index] == object {
                self.runtime.alpha_objects.swap_remove(index);
                return true;
            }
        }
        false
    }

    /// Batch form of [`Self::del_alpha_object`] for a frame hierarchy.
    pub fn del_alpha_objects<I: IntoIterator<Item = FrameKey>>(&mut self, objects: I) -> usize {
        let mut removed = 0;
        for object in objects {
            if self.del_alpha_object(object) {
                removed += 1;
            }
        }
        removed
    }

    /// GAME `0x5952f0` (RVA `0x1952f0`) `C_player::IndicatorSetAimed`
    /// (mafia-re `c894500` `game/actors/C_player.cpp:1552-1571`): updates the
    /// HUD indicator flags (`INDF_CROSSHAIR` and `INDF_AMMO`) based on the
    /// player's equipped weapon kind, camera sniper mode, carried box/body,
    /// and car/seat state.
    pub fn indicator_set_aimed(show_flags: &mut u32, ctx: IndicatorAimedContext) {
        if ctx.weapon_kind > WEAPON_KIND_FISTS && ctx.weapon_kind < WEAPON_KIND_THROWN {
            if ctx.camera_is_sniper || ctx.carrying_box || ctx.carrying_dead_body {
                *show_flags &= !INDF_CROSSHAIR;
            } else if ctx.car_is_car {
                if ctx.seat == HUMAN_SEAT_NONE {
                    *show_flags |= INDF_CROSSHAIR;
                }
            } else if !ctx.using_car_is_car {
                *show_flags |= INDF_CROSSHAIR;
            }
            *show_flags |= INDF_AMMO;
        } else {
            *show_flags &= !(INDF_AMMO | INDF_CROSSHAIR);
        }
    }

    /// GAME `0x595440` (RVA `0x195440`) `C_player::SetSniperMode(false)`
    /// (mafia-re `c894500` `game/actors/C_player.cpp:1593-1606`): when the
    /// camera is in `CAMERA_CP_SNIPER`, clears `human.sniper_mode` and returns
    /// the renderer/camera/frame effects (`SetWBuffer(true)`,
    /// `camera.SetSniperMode(false)`, and `frame->SetOn(!inside_view)` if
    /// `has_frame`). Leaves `human.sniper_mode` untouched and returns `None`
    /// when the camera is not in sniper mode.
    pub fn set_sniper_mode_off(
        human: &mut HumanState,
        camera_is_sniper: bool,
        has_frame: bool,
        camera_is_inside_view: bool,
    ) -> Option<SniperModeOffEffects> {
        if !camera_is_sniper {
            return None;
        }
        human.set_sniper_mode(false);
        Some(SniperModeOffEffects {
            restore_w_buffer: true,
            disable_camera_sniper_mode: true,
            frame_visible: has_frame.then_some(!camera_is_inside_view),
        })
    }
}

#[cfg(test)]
mod lock_tests {
    use super::*;
    use crate::human_actor::{HumanAnimationMachineSeed, HumanAuxiliarySeed, HumanProperties};
    fn human_seed() -> HumanSeed {
        HumanSeed {
            allocator_tag: 0xd7,
            animation_machine: HumanAnimationMachineSeed {
                untouched_word: 0xa5a5_a5a5,
            },
            previous_animation_code: 0,
            requested_animation_code: 0,
            human_type_mask: 0,
            current_properties: HumanProperties::from_record([0xa5; 64]),
            target_e: None,
            target_n: None,
            base_frame: None,
            auxiliary: std::array::from_fn(|_| HumanAuxiliarySeed {
                untouched_word: 0,
                padding: [0; 3],
                untouched_tail: [0; 16],
            }),
        }
    }
    #[test]
    fn lock_flag_starts_unlocked_and_stores_bool() {
        let mut human = HumanState::construct(human_seed());
        let mut player = PlayerState::construct(0xd7, &mut human);
        assert!(!player.controls_locked());
        player.set_controls_locked(true);
        assert!(player.controls_locked());
        player.set_controls_locked(false);
        assert!(!player.controls_locked());
    }
    #[test]
    // GAME 0x47b860 (RVA 0x7b860) C_player::SetCanCarDamage: the latch
    // starts cleared like the C_game::Init clear and stores the bool.
    fn can_car_damage_rva_7b860_starts_cleared_and_stores_bool() {
        let mut player = PlayerStatics::default();
        assert!(!player.can_car_damage());
        player.set_can_car_damage(true);
        assert!(player.can_car_damage());
        player.set_can_car_damage(false);
        assert!(!player.can_car_damage());
    }
    #[test]
    // GAME 0x58f160 (RVA 0x18f160) SetPlayerNaviPoint (mafia-re 113b5b6
    // game/actors/C_player.cpp:16-19): the point starts at none (NULL) and
    // round-trips through the setter.
    fn navi_point_rva_18f160_starts_none_and_stores_frame() {
        use crate::script_scheduler::FrameReferenceId;
        let mut player = PlayerStatics::default();
        assert_eq!(player.navi_frame(), None);
        player.set_player_navi_point(Some(FrameReferenceId::from_existing(7)));
        assert_eq!(
            player.navi_frame(),
            Some(FrameReferenceId::from_existing(7))
        );
        player.set_player_navi_point(None);
        assert_eq!(player.navi_frame(), None);
    }
    #[test]
    fn set_fade_alpha_for_human_reset_preserves_the_fade_target() {
        let mut human = HumanState::construct(human_seed());
        let mut player = PlayerState::construct(0xd7, &mut human);
        player.fade_alpha = 0.25;
        player.fade_target = 0.0;
        player.set_fade_alpha(1.0);
        assert_eq!((player.fade_alpha(), player.fade_target()), (1.0, 0.0));
    }
    #[test]
    // GAME 0x5961b0 (RVA 0x1961b0) C_player::FadeReset (mafia-re 113b5b6
    // game/actors/C_player.cpp:59-64): both fade words restore to 1.0; the
    // SetAlpha call stays with the frame owner.
    fn fade_reset_rva_1961b0_restores_unit_fades() {
        let mut human = HumanState::construct(human_seed());
        let mut player = PlayerState::construct(0xd7, &mut human);
        assert_eq!((player.fade_alpha(), player.fade_target()), (1.0, 1.0));
        player.fade_alpha = 0.25;
        player.fade_target = 0.0;
        player.apply_fade_reset();
        assert_eq!((player.fade_alpha(), player.fade_target()), (1.0, 1.0));
    }
    #[test]
    // GAME 0x595440 (RVA 0x195440) C_player::SetSniperMode (mafia-re c894500
    // game/actors/C_player.cpp:1592-1626): full on/off transitions, scope &
    // on-foot guards, FOV 0.12, w-buffer, frame visibility, and auto-aim.
    fn sniper_mode_rva_195440_gates_on_scope_foot_and_camera() {
        let mut human = HumanState::construct(human_seed());
        // Cannot enter sniper mode without ITEMF_SCOPE or while in a car.
        assert_eq!(
            PlayerState::set_sniper_mode(
                true,
                &mut human,
                SniperModeContext {
                    camera_is_sniper: false,
                    has_frame: true,
                    camera_is_inside_view: true,
                    in_car: false,
                    weapon_flags: 0,
                },
            ),
            None
        );
        assert!(!human.sniper_mode());
        assert_eq!(
            PlayerState::set_sniper_mode(
                true,
                &mut human,
                SniperModeContext {
                    camera_is_sniper: false,
                    has_frame: true,
                    camera_is_inside_view: true,
                    in_car: true,
                    weapon_flags: ITEMF_SCOPE,
                },
            ),
            None
        );
        assert!(!human.sniper_mode());

        // Scoped weapon on foot enters sniper mode and raises aimed + fire action.
        let entered = PlayerState::set_sniper_mode(
            true,
            &mut human,
            SniperModeContext {
                camera_is_sniper: false,
                has_frame: true,
                camera_is_inside_view: true,
                in_car: false,
                weapon_flags: ITEMF_SCOPE,
            },
        )
        .unwrap();
        assert_eq!(
            entered,
            SniperModeEffects {
                w_buffer: true,
                camera_sniper_mode: true,
                sniper_fov: Some(0.12),
                frame_visible: Some(false),
                entered_aimed: true,
                fire_action: Some(FireActionTable::Aimed),
                fire_step: Some(0),
            }
        );
        assert!(human.sniper_mode());
        assert!(human.aimed());

        // Already in sniper camera: entering again is a no-op.
        assert_eq!(
            PlayerState::set_sniper_mode(
                true,
                &mut human,
                SniperModeContext {
                    camera_is_sniper: true,
                    has_frame: true,
                    camera_is_inside_view: true,
                    in_car: false,
                    weapon_flags: ITEMF_SCOPE,
                },
            ),
            None
        );

        // Exiting sniper mode restores w-buffer, clears sniper_mode, unhides frame.
        let exited = PlayerState::set_sniper_mode(
            false,
            &mut human,
            SniperModeContext {
                camera_is_sniper: true,
                has_frame: true,
                camera_is_inside_view: false,
                in_car: false,
                weapon_flags: ITEMF_SCOPE,
            },
        )
        .unwrap();
        assert_eq!(
            exited,
            SniperModeEffects {
                w_buffer: true,
                camera_sniper_mode: false,
                sniper_fov: None,
                frame_visible: Some(true),
                entered_aimed: false,
                fire_action: None,
                fire_step: None,
            }
        );
        assert!(!human.sniper_mode());

        // Re-entering while already aimed does not re-trigger aimed transition.
        let reentered = PlayerState::set_sniper_mode(
            true,
            &mut human,
            SniperModeContext {
                camera_is_sniper: false,
                has_frame: false,
                camera_is_inside_view: false,
                in_car: false,
                weapon_flags: ITEMF_SCOPE,
            },
        )
        .unwrap();
        assert!(!reentered.entered_aimed);
        assert_eq!(reentered.fire_action, None);
        assert_eq!(reentered.fire_step, None);
        assert_eq!(reentered.frame_visible, None);
    }
    #[test]
    // GAME 0x595e10 (RVA 0x195e10) C_player::SetAlpha (mafia-re c894500
    // game/actors/C_player.cpp:1804-1811): applies transparency to alpha_base
    // first, then alpha_objects back-to-front.
    fn set_alpha_rva_195e10_sets_base_then_objects_in_reverse() {
        let mut human = HumanState::construct(human_seed());
        let mut player = PlayerState::construct(0xd7, &mut human);
        let mut calls = Vec::new();
        player.set_alpha(0.5, |k, a| calls.push((k, a.to_bits())));
        assert!(calls.is_empty());

        player.apply_game_init_pre_human(Some(FrameKey(10)));
        player.add_alpha_object(FrameKey(20));
        player.add_alpha_object(FrameKey(30));
        player.set_alpha(0.25, |k, a| calls.push((k, a.to_bits())));
        assert_eq!(
            calls,
            vec![
                (FrameKey(10), 0.25f32.to_bits()),
                (FrameKey(30), 0.25f32.to_bits()),
                (FrameKey(20), 0.25f32.to_bits()),
            ]
        );
    }
    #[test]
    // GAME 0x595c30 (RVA 0x195c30) C_player::SetCarDamage (mafia-re c894500
    // game/actors/C_player.cpp:1722-1731): latches car + 3000ms + INDF_CAR_DAMAGE
    // only when car is non-null and IsShowDamage() is true.
    fn car_damage_rva_195c30_latches_only_when_car_shows_damage() {
        let mut human = HumanState::construct(human_seed());
        let mut player = PlayerState::construct(0xd7, &mut human);
        let mut flags = 0u32;
        assert!(!player.set_car_damage(None, true, &mut flags));
        assert!(!player.set_car_damage(Some(0), true, &mut flags));
        assert!(!player.set_car_damage(Some(9), false, &mut flags));
        assert_eq!(player.damage_car(), None);
        assert_eq!(player.car_damage_time(), -1);
        assert_eq!(flags, 0);

        assert!(player.set_car_damage(Some(9), true, &mut flags));
        assert_eq!(player.damage_car(), Some(9));
        assert_eq!(player.car_damage_time(), CAR_DAMAGE_TIME);
        assert_eq!(flags, INDF_CAR_DAMAGE);
    }
    #[test]
    // GAME 0x58f2e0 (RVA 0x18f2e0) C_player::SaveGameGetSize (mafia-re
    // fe7e746 game/actors/C_player.cpp:111-116): base size plus the 0x22
    // packed payload (C_player.h:18-33).
    fn savegame_size_rva_18f2e0_adds_packed_payload() {
        assert_eq!(super::PLAYER_SAVEGAME_BYTES, 0x22);
        assert_eq!(PlayerState::savegame_size(0), 0x22);
        assert_eq!(PlayerState::savegame_size(64), 64 + 0x22);
    }
    #[test]
    // GAME 0x594180 (RVA 0x194180) C_player::GameDone horn shutdown
    // (mafia-re fe7e746 game/actors/C_player.cpp:1190-1200): the staged
    // slot clears and the handle goes out for the sound owner.
    fn horn_shutdown_rva_194180_clears_slot_and_hands_handle_out() {
        let mut human = HumanState::construct(human_seed());
        let mut player = PlayerState::construct(0xd7, &mut human);
        assert_eq!(player.take_horn_sound_for_shutdown(), None);
        player.horn_sound = Some(7);
        assert_eq!(player.take_horn_sound_for_shutdown(), Some(7));
        assert_eq!(player.horn_sound, None);
    }
    #[test]
    // GAME 0x5941c0 (RVA 0x1941c0) C_player::Collision lock guard
    // (mafia-re fe7e746 game/actors/C_player.cpp:1203-1210): locked
    // controls block the hit unless the police predicate allows it.
    fn collision_rva_1941c0_locked_only_without_police_permit() {
        assert!(!PlayerState::collision_blocked_by_lock(false, false));
        assert!(!PlayerState::collision_blocked_by_lock(false, true));
        assert!(PlayerState::collision_blocked_by_lock(true, false));
        assert!(!PlayerState::collision_blocked_by_lock(true, true));
    }
    #[test]
    // GAME 0x594210 (RVA 0x194210) C_player::Hit lives projection
    // (mafia-re fe7e746 game/actors/C_player.cpp:1214-1230): percent of
    // max energy, at least 1 while alive.
    fn hit_lives_rva_194210_percent_clamped_to_one_while_alive() {
        assert_eq!(PlayerState::player_hit_lives(150.0, 200.0, true), 75);
        assert_eq!(PlayerState::player_hit_lives(200.0, 200.0, true), 100);
        assert_eq!(PlayerState::player_hit_lives(0.0, 200.0, true), 1);
        assert_eq!(PlayerState::player_hit_lives(0.0, 200.0, false), 0);
    }
    #[test]
    // GAME 0x5942c0 (RVA 0x1942c0) C_player::UpdateControls (mafia-re
    // fe7e746 game/actors/C_player.cpp:1233-1238): linearity applies only
    // while the game runs and the player drives a car.
    fn steering_linearity_rva_1942c0_only_for_driven_car() {
        use super::DrivenCarRef;
        let car = Some(DrivenCarRef {
            is_car: true,
            seat: 0,
        });
        assert!(PlayerState::should_apply_steering_linearity(true, car));
        assert!(!PlayerState::should_apply_steering_linearity(false, car));
        assert!(!PlayerState::should_apply_steering_linearity(true, None));
        assert!(!PlayerState::should_apply_steering_linearity(
            true,
            Some(DrivenCarRef {
                is_car: false,
                seat: 0,
            })
        ));
        assert!(!PlayerState::should_apply_steering_linearity(
            true,
            Some(DrivenCarRef {
                is_car: true,
                seat: 1,
            })
        ));
    }
    #[test]
    // GAME 0x595390 (RVA 0x195390) C_player::ShootDeAimed recoil core
    // (mafia-re fe7e746 game/actors/C_player.cpp:1517-1530): weapon recoil
    // adds (a tenth in sniper mode), overflow resamples through one draw,
    // aim holds SHOOT_AIM_TIME.
    fn shoot_recoil_rva_195390_sniper_scales_and_overflow_resamples() {
        assert_eq!(super::SHOOT_AIM_TIME, 3000);
        assert_eq!(PlayerState::shoot_recoil_next(0.25, 0.5, false, 0.0), 0.75);
        assert_eq!(PlayerState::shoot_recoil_next(0.0, 2.0, true, 0.0), 0.2);
        assert_eq!(PlayerState::shoot_recoil_next(4.0, 4.0, false, 0.0), 0.8);
        assert_eq!(PlayerState::shoot_recoil_next(4.0, 4.0, false, 1.0), 1.0);
        assert_eq!(PlayerState::shoot_accuracy(0.75), 3.25);
        let mut human = HumanState::construct(human_seed());
        let mut player = PlayerState::construct(0xd7, &mut human);
        player.apply_shoot_recoil(0.5, false, 0.0);
        assert_eq!((player.aim_time(), player.recoil()), (3000, 0.5));
    }
    #[test]
    // GAME 0x595c60 (RVA 0x195c60) C_player::InvalidateCarDamage
    // (mafia-re fe7e746 game/actors/C_player.cpp:1671-1681): a watched
    // car clears the slot and reports the HUD hide flag; other cars
    // change nothing.
    fn invalidate_damage_rva_195c60_clears_match_and_reports_hide() {
        let mut human = HumanState::construct(human_seed());
        let mut player = PlayerState::construct(0xd7, &mut human);
        assert_eq!(player.invalidate_car_damage(9, false), None);
        player.damage_car = Some(ActorReferenceId::from_existing(9));
        player.car_damage_time = 3000;
        assert_eq!(player.invalidate_car_damage(4, false), None);
        assert_eq!(player.damage_car, Some(ActorReferenceId::from_existing(9)));
        assert_eq!(player.invalidate_car_damage(9, false), Some(true));
        assert_eq!((player.damage_car, player.car_damage_time), (None, -1));
        player.damage_car = Some(ActorReferenceId::from_existing(9));
        player.car_damage_time = 3000;
        assert_eq!(player.invalidate_car_damage(9, true), Some(false));
        assert_eq!((player.damage_car, player.car_damage_time), (None, -1));
        assert_eq!(player.invalidate_car_damage(0, false), None);
    }
    #[test]
    // GAME 0x596090 (RVA 0x196090) C_player::SetBoxer (mafia-re c894500
    // game/actors/C_player.cpp:1890-1912): scales r_hand then l_hand to
    // (2,2,2) when on or (1,1,1) when off and updates each found frame.
    fn boxer_rva_196090_scales_and_updates_r_hand_then_l_hand() {
        struct FakeHandHost {
            r_hand: Option<FrameKey>,
            l_hand: Option<FrameKey>,
            lookups: Vec<Vec<u8>>,
            log: Vec<(&'static str, FrameKey, [f32; 3])>,
        }
        impl BoxerHandFrameHost for FakeHandHost {
            fn find_child_frame(&mut self, name: &[u8]) -> Option<FrameKey> {
                self.lookups.push(name.to_vec());
                match name {
                    b"r_hand" => self.r_hand,
                    b"l_hand" => self.l_hand,
                    _ => None,
                }
            }
            fn set_scale(&mut self, frame: FrameKey, scale: [f32; 3]) {
                self.log.push(("scale", frame, scale));
            }
            fn update(&mut self, frame: FrameKey) {
                self.log.push(("update", frame, [0.0; 3]));
            }
        }

        let mut host = FakeHandHost {
            r_hand: Some(FrameKey(1)),
            l_hand: Some(FrameKey(2)),
            lookups: Vec::new(),
            log: Vec::new(),
        };
        let count = PlayerState::set_boxer(true, &mut host);
        assert_eq!(count, 2);
        assert_eq!(host.lookups, vec![b"r_hand".to_vec(), b"l_hand".to_vec()]);
        assert_eq!(
            host.log,
            vec![
                ("scale", FrameKey(1), [2.0, 2.0, 2.0]),
                ("update", FrameKey(1), [0.0; 3]),
                ("scale", FrameKey(2), [2.0, 2.0, 2.0]),
                ("update", FrameKey(2), [0.0; 3]),
            ]
        );

        // Turning off restores unit scale; missing r_hand still scales l_hand.
        host.r_hand = None;
        host.log.clear();
        let count = PlayerState::set_boxer(false, &mut host);
        assert_eq!(count, 1);
        assert_eq!(
            host.log,
            vec![
                ("scale", FrameKey(2), [1.0, 1.0, 1.0]),
                ("update", FrameKey(2), [0.0; 3]),
            ]
        );
    }
    #[test]
    // GAME 0x595e70 (RVA 0x195e70) C_player::ShowWeaponName (mafia-re
    // fe7e746 game/actors/C_player.cpp:1749-1762): the text id goes out
    // once per weapon; an empty hand in a car holding an item stays quiet.
    fn weapon_name_rva_195e70_reports_once_per_weapon() {
        use super::WEAPON_TEXT_BASE;
        let mut human = HumanState::construct(human_seed());
        let mut player = PlayerState::construct(0xd7, &mut human);
        assert_eq!(
            player.poll_weapon_name(5, 1, 0, false),
            Some(5 + WEAPON_TEXT_BASE)
        );
        assert_eq!(player.poll_weapon_name(5, 1, 0, false), None);
        assert_eq!(player.poll_weapon_name(6, 0, 9, true), None);
        assert_eq!(player.poll_weapon_name(6, 0, 9, true), None);
        assert_eq!(
            player.poll_weapon_name(7, 1, 9, true),
            Some(7 + WEAPON_TEXT_BASE)
        );
        assert_eq!(
            player.poll_weapon_name(8, 0, 0, true),
            Some(8 + WEAPON_TEXT_BASE)
        );
    }

    #[test]
    // GAME 0x594060 C_player::GameInit pre/post human halves.
    fn game_init_rva_194060_pre_and_post_human_reset_all_runtime_fields() {
        let mut human = HumanState::construct(human_seed());
        let mut player = PlayerState::construct(0xd7, &mut human);
        assert!(!player.holds_game_init_state());

        player.runtime.primary_controls = 0;
        player.runtime.turn_last = 1.5;
        player.runtime.turn_idle = 2.5;
        player.runtime.turn_pending = 3.5;
        player.runtime.always_run = false;
        player.runtime.horn = true;
        player.recoil = 0.75;
        player.aim_time = 2500;
        player.controls_locked = true;
        player.car_damage_time = 3000;
        player.damage_car = Some(ActorReferenceId::from_existing(42));
        player.runtime.side_step_state = 2;
        player.runtime.side_step_time = 99;
        player.shown_weapon = 9;
        player.runtime.car_free_look = true;
        player.runtime.manual_gearing = true;
        player.runtime.use_timer = 12;
        player.fade_alpha = 0.25;
        player.runtime.alpha_objects.push(FrameKey(77));
        player.runtime.horn_sound = Some(SoundKey::for_test(
            FrameKey(88),
            FrameReferenceId::from_existing(88),
        ));
        player.horn_sound = Some(88);
        player.runtime.horn_time = 400;

        player.apply_game_init_pre_human(Some(FrameKey(10)));
        assert!(player.holds_game_init_state());
        assert!(player.runtime.game_init_entered);
        assert_eq!(player.runtime.primary_controls, 0xffff);
        assert_eq!(player.runtime.turn_last, 0.0);
        assert_eq!(player.runtime.turn_idle, 0.0);
        assert_eq!(player.runtime.turn_pending, 0.0);
        assert!(player.runtime.always_run);
        assert!(!player.runtime.horn);
        assert_eq!(player.recoil(), 0.0);
        assert_eq!(player.aim_time(), 0);
        assert!(!player.controls_locked());
        assert_eq!(player.car_damage_time, -1);
        assert_eq!(player.damage_car, None);
        assert_eq!(player.runtime.side_step_state, 0);
        assert_eq!(player.runtime.side_step_time, 0);
        assert_eq!(player.shown_weapon, -1);
        assert!(!player.runtime.car_free_look);
        assert!(!player.runtime.manual_gearing);
        assert_eq!(player.runtime.use_timer, 536);
        assert_eq!(player.fade_alpha(), 1.0);
        assert_eq!(player.runtime.alpha_base, Some(FrameKey(10)));
        assert!(player.runtime.alpha_objects.is_empty());

        player.apply_game_init_post_human_with_human(&mut human);
        assert_eq!(player.runtime.horn_sound, None);
        assert_eq!(player.horn_sound, None);
        assert_eq!(player.runtime.horn_time, 0);
        assert!(human.inventory().messages());
        assert!(human.idle_anims());
    }

    #[test]
    // GAME 0x595cb0 AddAlphaObject & 0x595d70 DelAlphaObject.
    fn alpha_objects_deduplicate_report_fade_and_swap_remove() {
        let mut human = HumanState::construct(human_seed());
        let mut player = PlayerState::construct(0xd7, &mut human);
        assert!(!player.add_alpha_object(FrameKey(1)));
        assert!(!player.add_alpha_object(FrameKey(2)));
        assert!(!player.add_alpha_object(FrameKey(3)));
        assert!(!player.add_alpha_object(FrameKey(2)));
        assert_eq!(
            player.runtime.alpha_objects,
            vec![FrameKey(1), FrameKey(2), FrameKey(3)]
        );

        player.fade_alpha = 0.5;
        assert!(player.add_alpha_object(FrameKey(4)));
        assert_eq!(
            player.runtime.alpha_objects,
            vec![FrameKey(1), FrameKey(2), FrameKey(3), FrameKey(4)]
        );

        assert!(player.del_alpha_object(FrameKey(2)));
        // Native cbDelAlpha swaps with back element (FrameKey(4)) and pops.
        assert_eq!(
            player.runtime.alpha_objects,
            vec![FrameKey(1), FrameKey(4), FrameKey(3)]
        );
        assert!(!player.del_alpha_object(FrameKey(99)));
    }

    #[test]
    // GAME 0x5952f0 C_player::IndicatorSetAimed.
    fn indicator_set_aimed_rva_1952f0_matches_all_weapon_and_car_gates() {
        use crate::human_actor::{WEAPON_KIND_PISTOL, WEAPON_KIND_SMG};
        use crate::indicators::INDF_PLAYER;

        // Fists clear both AMMO and CROSSHAIR, preserving other flags.
        let mut flags = INDF_PLAYER | INDF_AMMO | INDF_CROSSHAIR;
        PlayerState::indicator_set_aimed(
            &mut flags,
            IndicatorAimedContext {
                weapon_kind: WEAPON_KIND_FISTS,
                seat: HUMAN_SEAT_NONE,
                ..IndicatorAimedContext::default()
            },
        );
        assert_eq!(flags, INDF_PLAYER);

        // Pistol on foot sets both CROSSHAIR and AMMO.
        PlayerState::indicator_set_aimed(
            &mut flags,
            IndicatorAimedContext {
                weapon_kind: WEAPON_KIND_PISTOL,
                seat: HUMAN_SEAT_NONE,
                ..IndicatorAimedContext::default()
            },
        );
        assert_eq!(flags, INDF_PLAYER | INDF_CROSSHAIR | INDF_AMMO);

        // Sniper camera removes CROSSHAIR but keeps AMMO.
        PlayerState::indicator_set_aimed(
            &mut flags,
            IndicatorAimedContext {
                weapon_kind: WEAPON_KIND_PISTOL,
                camera_is_sniper: true,
                seat: HUMAN_SEAT_NONE,
                ..IndicatorAimedContext::default()
            },
        );
        assert_eq!(flags, INDF_PLAYER | INDF_AMMO);

        // Carrying a box or dead body removes CROSSHAIR but keeps AMMO.
        flags = INDF_CROSSHAIR;
        PlayerState::indicator_set_aimed(
            &mut flags,
            IndicatorAimedContext {
                weapon_kind: WEAPON_KIND_SMG,
                carrying_box: true,
                seat: HUMAN_SEAT_NONE,
                ..IndicatorAimedContext::default()
            },
        );
        assert_eq!(flags, INDF_AMMO);

        // Seated inside a car (seat != -1): leaves CROSSHAIR untouched, sets AMMO.
        flags = 0;
        PlayerState::indicator_set_aimed(
            &mut flags,
            IndicatorAimedContext {
                weapon_kind: WEAPON_KIND_PISTOL,
                car_is_car: true,
                seat: 0,
                ..IndicatorAimedContext::default()
            },
        );
        assert_eq!(flags, INDF_AMMO);

        // Truck back (car_is_car && seat == -1): sets both CROSSHAIR and AMMO.
        flags = 0;
        PlayerState::indicator_set_aimed(
            &mut flags,
            IndicatorAimedContext {
                weapon_kind: WEAPON_KIND_PISTOL,
                car_is_car: true,
                seat: HUMAN_SEAT_NONE,
                ..IndicatorAimedContext::default()
            },
        );
        assert_eq!(flags, INDF_CROSSHAIR | INDF_AMMO);

        // Thrown weapons clear both AMMO and CROSSHAIR.
        PlayerState::indicator_set_aimed(
            &mut flags,
            IndicatorAimedContext {
                weapon_kind: WEAPON_KIND_THROWN,
                seat: HUMAN_SEAT_NONE,
                ..IndicatorAimedContext::default()
            },
        );
        assert_eq!(flags, 0);
    }

    #[test]
    // GAME 0x595440 C_player::SetSniperMode(false).
    fn set_sniper_mode_off_rva_195440_clears_only_when_camera_is_sniper() {
        let mut human = HumanState::construct(human_seed());
        human.set_sniper_mode(true);

        // Non-sniper camera leaves human.sniper_mode untouched.
        assert_eq!(
            PlayerState::set_sniper_mode_off(&mut human, false, true, false),
            None
        );
        assert!(human.sniper_mode());

        // Sniper camera with outside view turns frame visible.
        assert_eq!(
            PlayerState::set_sniper_mode_off(&mut human, true, true, false),
            Some(SniperModeOffEffects {
                restore_w_buffer: true,
                disable_camera_sniper_mode: true,
                frame_visible: Some(true),
            })
        );
        assert!(!human.sniper_mode());

        // Inside view hides frame; absent frame yields None.
        human.set_sniper_mode(true);
        assert_eq!(
            PlayerState::set_sniper_mode_off(&mut human, true, true, true),
            Some(SniperModeOffEffects {
                restore_w_buffer: true,
                disable_camera_sniper_mode: true,
                frame_visible: Some(false),
            })
        );
        assert_eq!(
            PlayerState::set_sniper_mode_off(&mut human, true, false, false),
            Some(SniperModeOffEffects {
                restore_w_buffer: true,
                disable_camera_sniper_mode: true,
                frame_visible: None,
            })
        );
    }
}
