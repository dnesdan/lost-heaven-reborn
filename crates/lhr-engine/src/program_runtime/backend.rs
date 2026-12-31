//! Runtime effects, backend trait, session commands, and errors for `program_runtime`.
#![forbid(unsafe_code)]

use super::{
    ActStateParameter, ActorReferenceId, BlockParameter, CProgram, ChangeMissionParameter,
    DetectorSignalParameter, EndOfMissionParameter, EventParameter, FlowParameter,
    FrameReferenceId, GameClockSource, GameRandomSource, GameScriptEvent, GetActorsDistParameter,
    GunShopStatus, HumanPropertyParameter, HumanTalkParameter, IfFltParameter,
    InstructionParameter, NameParameter, PairParameter, PlayerPoliceQuery, ProgramActorRegisters,
    ProgramVtable, QuadParameter, RemainingParameter, RuntimeLookupWorld, RuntimeStage,
    RuntimeView, ScalarParameter, ScriptBoxCommand, ScriptCarStep, ScriptCarUse, ScriptControl,
    ScriptDriveDeath, ScriptDriveOrder, ScriptDriveStatus, ScriptEntityAction, ScriptEventProgram,
    ScriptGarageCommand, ScriptGarageResult, ScriptGunShopCall, ScriptHumanAction, ScriptJobPoll,
    ScriptLineHit, ScriptObjectCommand, ScriptObjectWorld, ScriptPresentationCommand,
    ScriptPresentationWorld, ScriptRegisterSource, ScriptStackCommand, ScriptVehicleCommand,
    SetEventParameter,
};

/// Resolved target for `ENEMY_LOOKTO` (`0x1003`) and `HUMAN_LOOKTOACTOR` (`82`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScriptLookTarget {
    Node(u16),
    Actor(ActorReferenceId),
    Frame(FrameReferenceId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScriptFilmCommand {
    SetMusic(i32),
    GetMusic { register: usize, index: i32 },
    SetPosition { handle: i32, position_ms: u32 },
    GetPosition { handle: i32, register: usize },
    Credits,
}

/// Compact setpiece, chapter, and mode script action tag carried by
/// [`RuntimeEffect::SetpieceOp`]. Keeps `size_of::<RuntimeEffect>() <= 80`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetpieceOpKind {
    /// `CMD_CAMERA_SETSWING` (`53`, `C_program.cpp:3848-3859`):
    /// `target` = `Frame(frm)` or `None`; `arg0` = `on` (0/1);
    /// `arg2_bits` = `(swing * 0.01f32).to_bits()`.
    CameraSetSwing,
    /// `CMD_AIRPLANE_START` (`54`, `C_program.cpp:3860-3872`):
    /// `target` = `Actor(plane)`; `arg0` = mode/path;
    /// `arg2_bits` = `(speed_kmh / 3.6f32).to_bits()` (m/s).
    AirplaneStart,
    /// `CMD_AIRPLANE_START2` (`55`, `C_program.cpp:5540-5547`):
    /// `target` = `Actor(plane)`.
    AirplaneStart2,
    /// `CMD_AIRPLANESHOWDAMAGE` (`341`, `C_program.cpp:7895-7902`):
    /// `target` = `Actor(plane)`; `arg0` = `show` (0/1).
    AirplaneShowDamage,
    /// `CMD_WAGON_SETEVENT` (`160`, `C_program.cpp:5548-5555`):
    /// `target` = `ActorPair(wagon, owner)` when the issuing program has an
    /// owner actor else `Actor(wagon)`; `arg0` = `event_id`.
    WagonSetEvent,
    /// `CMD_CAR_SETDOOROPEN` (`141`, `C_program.cpp:5337-5355`):
    /// `target` = `Actor(car)`; `arg0` = `seat` (`>= 0`);
    /// `arg2_bits` = `(open_percent * 0.01f32).clamp(0.0, 1.0).to_bits()`.
    CarSetDoorOpen,
    /// `CMD_CAR_SETSPECCOLL` (`162`, `C_program.cpp:5565-5590`):
    /// `target` = `Actor(car)`; `arg0` = `enable` (0/1).
    CarSetSpecColl,
    /// `CMD_SETMODELTOCAR` (`173`, `C_program.cpp:5679-5697`):
    /// `target` = `Frame(model_frame)`.
    SetModelToCar,
    /// `CMD_HUMAN_ENTERTOTRUCK` (`338`, `C_program.cpp:7859-7878`):
    /// `target` = `ActorPair(human, truck)`; `arg0` = `enter` (0/1).
    HumanEnterToTruck,
    /// `CMD_SETPLAYERWFALLEVENT` (`302`, `C_program.cpp:4993-5006`):
    /// `target` = `Actor(recipient)` to register or `None` to clear `(NULL, 0)`;
    /// `arg0` = `event_id` (`0` when clearing).
    SetPlayerWFallEvent,
    /// `CMD_BRIDGE_SHUTDOWN` (`316`, `C_program.cpp:7573-7580`):
    /// `target` = `Actor(bridge)`; `arg0` = `shut_down` (0/1).
    BridgeShutdown,
    /// `CMD_ACTOR_DELETE` (`220`, `C_program.cpp:6301-6308`):
    /// `target` = `Actor(temp_actor)`.
    ActorDelete,
    /// `CMD_CITYCACHING_TICK` (`328`, `C_program.cpp:7711-7718`):
    /// `target` = `None`.
    CityCachingTick,
    /// `CMD_TAXIDRIVER_ENABLE` (`368`, `C_program.cpp:8228-8234`):
    /// `target` = `None`; `arg0` = `enable` (0/1).
    TaxiDriverEnable,
    /// `CMD_M7_ZASTAVZKURVENEPOLISE` (`393`, `C_program.cpp:8642-8645`):
    /// `target` = `None`. Stops motorized police units (`ZastavMotorizovaneJednotky`).
    M7StopMotorizedPolice,
    /// `CMD_ENTITY_USE_RAILWAY` (`0x1015`, `jp_ai_entity.cpp:8454, 10590-10719`):
    /// `target` = `Actor(entity)`; `arg2_bits` = `radius_sq.to_bits()`
    /// where `radius_sq = (d * d) as f32`.
    EntityUseRailway,
    /// `CMD_ENTITY_EXIT_RAILWAY` (`0x101b`, `jp_ai_entity.cpp:8560, 10862-10921`):
    /// `target` = `Actor(entity)`.
    EntityExitRailway,
    /// `CMD_ENTITY_BOX_GOTO` (`0x101e`, `jp_ai_entity.cpp:8598, 10983-11016`):
    /// `target` = `Actor(entity)`; `arg0` = `box_group_id`;
    /// `arg2_bits` = `stop_dist.to_bits()` (defaults to `2.0f32` when omitted).
    EntityBoxGoto,
    /// `CMD_ENTITY_BOX_TAKE` (`0x101f`, `jp_ai_entity.cpp:8618, 11017-11035`):
    /// `target` = `Actor(entity)`; `arg0` = `box_group_id`.
    EntityBoxTake,
    /// `CMD_ENTITY_BOX_PUT` (`0x1020`, `jp_ai_entity.cpp:8631, 11036-11050`):
    /// `target` = `Actor(entity)`.
    EntityBoxPut,
    /// `CMD_HUMAN_LOOKTOFRAME` (`83`, `C_program.cpp:4251-4283`):
    /// - Look at frame (`arg1 == 1`): `target` = `ActorFrame(human, frame)`;
    ///   `arg0 == 1` calls `SetLookFrame(frame)`, `arg0 == 0` calls
    ///   `PoseSetPoseNormal(frame.world_pos)` (NO `+1.7` Y offset).
    /// - Clear (`arg1 == 0`, out-of-range `frame_reg`): `target` = `Actor(human)`,
    ///   calls `PoseNullRotate()`.
    HumanLookToFrame,
    /// `CMD_CAR_SETPROJECTOR` (`199`, `C_program.cpp:6019-6030`):
    /// `target` = `Actor(car)`; `arg0` = `x.to_bits() as i32`,
    /// `arg1` = `y.to_bits() as i32`, `arg2_bits` = `z.to_bits()`
    /// (`C_car::SetProjectorSize(VLIGHT_PROJECTOR_MAIN, [x, y, z])`).
    CarSetProjector,
    /// `CMD_HUMAN_THROWGRENADE` (`345`, `C_program.cpp:7986-8012`):
    /// `target` = `Actor(human)`; `arg0` = `clamped_angle_deg.to_bits() as i32`
    /// (already clamped with exact PC quirk `< -45.0 => 45.0`, `> 80.0 => 80.0`);
    /// `arg2_bits` = `speed.to_bits()`.
    HumanThrowGrenade,
    /// `CMD_NPC_SHUTUP` (`379`, `C_program.cpp:8373-8376`):
    /// `target` = `None`; `arg0` = `valid_scream` (`1` when script arg `== 0`,
    /// `0` when script arg `!= 0`, matching `SetGlobalValidScream(val == 0)` /
    /// `TrafficGameFlags::set_valid_scream(arg0 != 0)`);
    /// `arg1` = `shut_up` (`1` when script arg `!= 0`, `0` when `== 0`).
    NpcShutUp,
    /// `CMD_HUMAN_SHUTUP` (`383`, `C_program.cpp:8418-8427`):
    /// `target` = `Actor(human)`; `arg0` = `shut_up` (`0/1`, `C_human::SetShutUp`).
    HumanShutUp,
    /// `CMD_ENTITY_ACTION_SIDELOOK` (`0x1017`, `jp_ai_entity.cpp:10747-10776`):
    /// `target` = `ActorPair(entity, target_actor)`; `arg0` = `duration_ms`.
    EntitySideLook,
    /// `CMD_ENTITY_ACTION_BACKLOOK` (`0x1018`, `jp_ai_entity.cpp:10777-10808`):
    /// `target` = `Actor(entity)`; `arg0` = `2000` (`AIACTION_HOSTILECOVERAGE` duration ms).
    EntityBackLook,
    /// `CMD_ENTITY_GROUP_DEL` (`0x102c`, `jp_ai_entity.cpp:11289-11309`):
    /// `target` = `Actor(member_entity)`; `arg0` = `group_id as i32`,
    /// `arg2_bits` = `group_id` (`u32`).
    EntityGroupDel,
    /// `CMD_ENTITY_NAROHYSEVYSER` (`0x1038`, `jp_ai_entity.cpp:11620-11628`):
    /// `target` = `Actor(entity)`; zeroes `fight_modes.modes[FIGHTMODE_CORNER].weight`.
    EnemyIgnoreCorners,
}

/// Typed actor/frame reference payload for [`RuntimeEffect::SetpieceOp`],
/// preserving live [`ActorReferenceId`] and [`FrameReferenceId`] incarnations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetpieceTarget {
    None,
    Actor(ActorReferenceId),
    Frame(FrameReferenceId),
    ActorPair(ActorReferenceId, ActorReferenceId),
    ActorFrame(ActorReferenceId, FrameReferenceId),
}

/// Value payload for [`RuntimeEffect::RemoteRegisterWrite`]
/// (`SET_REMOTE_FLOAT` 230, `SET_REMOTE_FRAME` 231, `SET_REMOTE_ACTOR` 232).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemoteRegisterValue {
    Float(u32),
    Frame(Option<FrameReferenceId>),
    Actor(Option<ActorReferenceId>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuntimeEffect {
    Film(ScriptFilmCommand),
    SceneObject(ScriptObjectCommand),
    Presentation(ScriptPresentationCommand),
    AllocateWorkingSource(usize),
    ReleaseWorkingSource,
    AllocateScalar,
    ConvertScalar,
    AllocateName,
    ConvertNameRegister,
    ReleaseName(u32),
    AllocatePair,
    ConvertPair(usize),
    ReleasePair(u32),
    AllocateQuad,
    ConvertQuad(usize),
    ReleaseQuad(u32),
    AllocateActState,
    ConvertActStateActor,
    ConvertActState,
    ReleaseActState(u32),
    AllocateBlock,
    ReleaseBlock(u32),
    AllocateIfFlt,
    ConvertIfFlt(usize),
    ReleaseIfFlt(u32),
    AllocateEvent,
    ConvertEventId,
    ConvertEventExtra,
    ReleaseEvent(u32),
    AllocateSetEvent,
    ConvertSetEventRegister,
    ConvertSetEventId,
    ReleaseSetEvent(u32),
    AllocateDetectorSignal,
    ConvertDetectorSignalRegister,
    ReleaseDetectorSignal(u32),
    AllocateGetActorsDist,
    ConvertGetActorsDist(usize),
    ReleaseGetActorsDist(u32),
    /// POLICEMANAGER_ADD (136): registers the resolved human (and optional car)
    /// with `C_shvestky::AddPerson` (GAME `0x49c7e0`, `C_program.cpp:5060-5078`).
    PoliceManagerAdd {
        human: u32,
        car: Option<u32>,
    },
    /// POLICEMANAGER_DEL (137): removes the resolved human from
    /// `C_shvestky::DelPerson` (GAME `0x49ca50`, `C_program.cpp:5079-5094`).
    PoliceManagerDel(u32),
    /// POLICEMANAGER_SETSPEED (138): stores `(limit, arrest)` m/s on
    /// `C_shvestky::SetSpeed` (GAME `0x47b4f0`, `C_program.cpp:5817-5823`).
    PoliceManagerSetSpeed {
        limit_bits: u32,
        arrest_bits: u32,
    },
    /// GET_PM_STATE (175): writes `1.0` into `float_register` when
    /// `GetHumanStatus(human) & mask != 0` (`C_program.cpp:5447-5459`).
    GetPoliceHumanStatusBit {
        human: u32,
        float_register: usize,
        mask: u32,
    },
    /// GET_PM_CRASHTIME (176): writes `GetCrashTime(human)` into `float_register`
    /// (`C_program.cpp:5460-5471`).
    GetPoliceCrashTime {
        human: u32,
        float_register: usize,
    },
    /// GET_PM_FIRETIME (177): writes `GetFireTime(human)` into `float_register`
    /// (`C_program.cpp:5887-5899`).
    GetPoliceFireTime {
        human: u32,
        float_register: usize,
    },
    /// GET_PM_HUMANSTATE (179): writes `JakPicusNaTomJest(human)` into `float_register`
    /// (`C_program.cpp:7965-7977`).
    GetPoliceHumanState {
        human: u32,
        float_register: usize,
    },
    /// SETMISSIONNAMEID (121): `mafiaLoadSave.SetMissionNameID(id)` (`C_program.cpp:4823-4825`).
    SetMissionNameId(u32),
    /// GETACTIVEPLAYER (211): writes `act_mission->GetGame()->GetPlayer()` into
    /// `actor_register` (`C_program.cpp:5830-5837`).
    GetActivePlayer(usize),
    /// ENABLEMAP (313): `mafiaIndicators.MapEnable(on)` (`C_program.cpp:7010-7012`).
    HudEnableMap(bool),
    /// PM_SHOWSYMBOL (332): shows or hides HUD police symbol when police manager
    /// is inactive (`C_program.cpp:7214-7255`).
    PmShowSymbol(i32),
    /// PM_SHOWPROGRESS (333): toggles `INDF_PROGRESS` when police manager is
    /// inactive (`C_program.cpp:7256-7263`).
    PmShowProgress(bool),
    /// PM_SETPROGRESS (334): stores clamped progress `[0.0, 1.0]` when police
    /// manager is inactive (`C_program.cpp:7264-7278`).
    PmSetProgress(u32),
    /// WEATHER_PREPAREBUFFER (350): `SetWeatherBuffer(value)` (`C_program.cpp:7442-7444`).
    WeatherPrepareBuffer(i32),
    /// FREERIDE_SCOREON (364): `ScoreSetOn(on)` (`C_program.cpp:7578-7580`).
    FreerideScoreOn(bool),
    /// FREERIDE_SCORESET (365): `ScoreSet(value)` (`C_program.cpp:7589-7600`).
    FreerideScoreSet(i32),
    /// FREERIDE_SCOREGET (366): writes `GetScore()` into `float_register`
    /// (`C_program.cpp:7581-7588`).
    FreerideScoreGet(usize),
    /// FREERIDE_SCOREADD (367): `ScoreSet(GetScore() + delta)` (`C_program.cpp:7601-7611`).
    FreerideScoreAdd(i32),
    /// TIMER_GETINTERVAL (370): writes `TimerGetInterval` (or `0.0` if hidden)
    /// into `float_register` (`C_program.cpp:7636-7651`).
    TimerGetInterval(usize),
    /// TIMER_SETINTERVAL (371): `TimerSetInterval(interval)` when `INDF_TIMER`
    /// is shown (`C_program.cpp:7652-7661`).
    TimerSetInterval(u32),
    /// GETLASTSAVENUM (388): writes `SaveGameGetSelectedNumber()` into
    /// `float_register` (`C_program.cpp:7887-7894`).
    GetLastSaveNum(usize),
    /// DETECTOR_WAITFORUSE (32) (`C_detector.cpp:453-459`, `CreateUO` `0x433b80`):
    /// registers a detector waiting for player use `(actor, action, in_sector)`.
    /// Leaving `fields.scheduler.program_counter` unchanged parks the detector
    /// (`ACTSTATE_INACTIVE`); advancing it consumes a fired use trigger.
    DetectorWaitForUse {
        actor: ActorReferenceId,
        action: i32,
        in_sector: bool,
    },
    /// Host notification after a VM change to the live human's inventory.
    /// Only the current player owns the HUD and keyboard shortcuts.
    InventoryWritten(ActorReferenceId),
    /// Read-only diagnostic after HUMAN_SET8SLOT has changed the live owner.
    HumanSet8Slot {
        human: u32,
        enabled: bool,
    },
    /// GETMISSIONNUMBER (84) (`C_program.cpp:4153-4160`): writes
    /// `act_mission->GetMissionNumber()` into `float_register`.
    GetMissionNumber(usize),
    /// FRM_SETPOS (250) (mafia-re 2a0d9f5 game/mission/C_program.cpp:6690-6712): updates the resolved
    /// frame's local position from three consecutive float registers.
    FrameSetPos {
        frame: FrameReferenceId,
        pos_bits: [u32; 3],
    },
    /// mafiaIndicators.FadeInOut(fade to dark, time ms, colour 0) (ZATMYSE).
    HudFadeInOut(bool, u32),
    /// mafiaIndicators.PlayerSetLives(lives).
    HudPlayerLives(u32),
    /// mafiaIndicators.PlayerSetWingmanName(slot, name).
    HudWingmanName(u32, u32),
    /// mafiaIndicators.PlayerSetWingmanLives(slot, lives).
    HudWingmanLives(u32, u32),
    /// mafiaIndicators.AddFlags(flags).
    HudAddFlags(u32),
    AllocateHumanProperty,
    ConvertHumanProperty(usize),
    ReleaseHumanProperty(u32),
    AllocateHumanTalk,
    ConvertHumanTalk(usize),
    ReleaseHumanTalk(u32),
    AllocateEndOfMission,
    ConvertEndOfMission(usize),
    ReleaseEndOfMission(u32),
    AllocateChangeMission,
    ReleaseChangeMission(u32),
    AllocateRemaining(usize),
    ConvertRemaining(usize),
    ReleaseRemaining(u32),
    AllocateFlow,
    ConvertFlowOperand(usize),
    ReleaseFlow(u32),
    AllocateRecords(usize),
    ReleaseOldRecordBacking,
    ReleaseScalar(u32),
    ReleaseActors,
    ReleaseFrames,
    AllocateActors(u32),
    AllocateFrames(u32),
    AllocateFloats(u32),
    ReleaseFloats,
    /// Game night-mission latch (`GAME_NIGHTMISSION` 81): true when the
    /// command's integer operand is nonzero, matching
    /// `SetNightMission(*(int *)params != 0)`. Unlike the allocation
    /// lifecycle variants above, this carries game state to the backend;
    /// a backend without game ownership records it without applying.
    SetNightMission(bool),
    /// Light-cache system switch (`USE_LIGHTCACHE` 180): matches
    /// `C_game::UseLightCacheSystem()` with no operands. REA Ghidra
    /// `ev_1dd1161a…` (24 instructions, 0 params, 1 callee) recovers the
    /// body: copy the game word at +0x16C to +0x170, store -1 at +0x178,
    /// then call `RecomputeLightCache` 0x5b5d40. That callee (REA
    /// `ev_a85d8749…`, 99 instructions) treats +0x16C/+0x170 as begin/end
    /// of a frame-pointer array: with a nonempty array it sets +0x178 to
    /// 0x7E7, refreshes stale world matrices (flag 0x20 at +0xAC), and
    /// switches each frame on/off by camera distance against its +0x16C
    /// range plus the camera +0x148 range plus 15.0, then stores -1 back.
    /// Session backends collect the active scene's lights at dispatch.
    /// Recording backends keep the operandless request.
    UseLightCache,
    /// City-traffic visibility latch (`SETCITYTRAFFICVISIBLE` 213): true when
    /// the command's integer operand is nonzero, matching
    /// `SetTrafficVisible(p[0] != 0)` (mafia-re 113b5b6
    /// game/mission/C_program.cpp:5677, C_game::SetTrafficVisible GAME
    /// 0x5a8470 STUB). A backend without game ownership records it without
    /// applying; the traffic_generator visible flag is the future owner.
    SetCityTrafficVisible(bool),
    /// Animation preload clear (`NOANIMPRELOAD` 307): matches
    /// `SetAnimPreload(false)` (mafia-re 113b5b6
    /// game/mission/C_program.cpp:6766, C_game::SetAnimPreload GAME 0x47b690).
    /// A backend without game ownership records it without applying; the
    /// animation_catalog preload flag is the future owner.
    DisableAnimPreload,
    /// Timer start (`TIMERON` 50): matches `TimerSetTime(p[0..2])`,
    /// `TimerSetInterval(p[3])`, `AddFlags(INDF_TIMER)` and
    /// `C_traffic_generator::ZrusVsechnyMavajici()` (mafia-re fe7e746
    /// game/mission/C_program.cpp:3547-3555). Carries the raw hour,
    /// minute, second and interval words.
    TimerOn(u32, u32, u32, u32),
    RegisterEvent(GameScriptEvent, Option<ActorReferenceId>, i32),
    MissionStack(ScriptStackCommand),
    /// Mission objective staging (`MISSION_OBJECTIVES` 164): matches
    /// `ObjectivesAdd(*(int *)params)` (mafia-re 113b5b6
    /// game/mission/C_program.cpp:5164-5166, `G_LoadSaveClass::ObjectivesAdd`
    /// GAME 0x60b6c0). Carries the raw integer id; the cast to the objective
    /// word matches the native pass-by-value conversion.
    MissionObjectivesAdd(i32),
    /// Mission objective removal (`MISSION_OBJECTIVESREMOVE` 165): matches
    /// `ObjectivesRemove(*(int *)params)` (mafia-re 113b5b6
    /// game/mission/C_program.cpp:5167-5169,
    /// `G_LoadSaveClass::ObjectivesRemove` GAME 0x60b8a0). Carries the raw
    /// integer id.
    MissionObjectivesRemove(i32),
    /// Mission objective reset (`MISSION_OBJECTIVESCLEAR` 166): matches
    /// `ObjectivesClear()` (mafia-re 113b5b6
    /// game/mission/C_program.cpp:5170-5172, `G_LoadSaveClass::ObjectivesClear`
    /// GAME 0x60b690). No operands.
    MissionObjectivesClear,
    /// Mission 6 race initialization (`RACING_MISSION6_INIT` 167): matches
    /// `RacingMisse06(p[0], p[1], p[2], p[3])` (mafia-re
    /// game/mission/C_program.cpp:5618-5624; GAME 0x549d00).
    RacingMission6Init {
        laps: u32,
        opponents: u32,
        circuit: u32,
        car_id: u32,
    },
    /// Intro subtitle staging (`INTRO_SUBTITLE_ADD` 239): matches
    /// `IntroSubtitlesAdd(p[0], p[1])` (mafia-re 113b5b6
    /// game/mission/C_program.cpp:6033-6039). Carries the raw integer pair;
    /// HUD display stays deferred.
    IntroSubtitleAdd(u32, u32),
    /// Simple subtitle staging (`SUBTITLE_ADD` 240): matches
    /// `IntroSubtitlesAddSimple(*(int *)params)` (mafia-re 113b5b6
    /// game/mission/C_program.cpp:7554-7557). Carries the raw integer id.
    SubtitleAdd(u32),
    /// Stream play request (`STREAM_PLAY` 183): matches
    /// `GetIShow((int)float_regs[i])->Play()` with the music-volume,
    /// stored-volume and city-music follow-ups (mafia-re fe7e746
    /// game/mission/C_program.cpp:5301-5314). Carries the resolved integer
    /// show handle, not the float register. A missing show advances
    /// silently through the backend (native null guard). The session
    /// starts a live show and the audio bridge consumes its next block.
    PlayStream(i32),
    /// Script autosave request (`AUTOSAVEGAME` 129 / `AUTOSAVEGAMEFULL` 130):
    /// matches `mafiaLoadSave.SaveGameFromScript(p[0], full, p[1] != 0)`
    /// (mafia-re fe7e746 game/mission/C_program.cpp:4953-4964; GAME 0x6072f0).
    AutoSaveGame {
        slot: u32,
        full: bool,
        message: bool,
    },
    /// Stream create & open request (`STREAM_CREATE` 181): matches
    /// `show = CreateIShow(0); float_regs[reg] = (float)show; OpenIShow(name, show)`
    /// (mafia-re fe7e746 game/mission/C_program.cpp:5475-5485; GAME 0x5b5e90/0x5b6110).
    CreateStream {
        register: usize,
        name: [u8; 64],
        name_len: u8,
    },
    /// Stream pause (`STREAM_PAUSE` 184, `C_program.cpp:5502-5512`).
    PauseStream(i32),
    /// Stream stop & rewind (`STREAM_STOP` 185, `C_program.cpp:5513-5526`).
    StopStream(i32),
    /// Stream destroy (`STREAM_DESTROY` 186, `C_program.cpp:5527-5533`; GAME 0x5b62c0).
    DestroyStream(i32),
    /// Stream volume fade (`STREAM_FADEVOL` 187, `C_program.cpp:5560-5566`; GAME 0x5b6710).
    FadeStream {
        handle: i32,
        from_bits: u32,
        to_bits: u32,
        time_ms: i32,
    },
    /// Stream loop switch (`STREAM_SETLOOP` 188, `C_program.cpp:5567-5573`; GAME 0x5b6580).
    LoopStream {
        handle: i32,
        looping: bool,
    },
    /// Police manager activation (`POLICEMANAGER_ON` 135, `C_program.cpp:5053-5058`;
    /// `C_shvestky::SetActive(true, arrest_text, unknown2)`, GAME 0x49b860).
    PoliceManagerOn {
        arrest_text: u32,
        unknown2: bool,
    },
    /// Timer off (`TIMEROFF` 51, `C_program.cpp:3729-3731`:
    /// `mafiaIndicators.RemoveFlags(INDF_TIMER)`).
    TimerOff,
    /// Clear differences (`CLEARDIFFERENCES` 69, `C_program.cpp:3967-3969`:
    /// `act_mission->GetGame()->SetClearDiffData()`).
    ClearDifferences,
    /// City music pause toggle (`CITYMUSIC_OFF` 318 -> `true`,
    /// `CITYMUSIC_ON` 319 -> `false`; `C_program.cpp:7046-7051`, GAME 0x5ae300).
    CityMusicPaused(bool),
    /// Mission end (`ENDOFMISSION` 37, `C_program.cpp:4927-4972`).
    EndOfMission {
        status: i32,
        text_id: i32,
        sound_name: [u8; 64],
        sound_name_len: u8,
    },
    /// Mission transition (`CHANGE_MISSION` 52, `C_program.cpp:3791-3835`).
    /// The two byte strings remain borrowed from the current instruction.
    ChangeMission {
        owner: Option<ActorReferenceId>,
    },
    /// Difference file load request (`LOADDIFFERENCES` 68, `C_program.cpp:4059`).
    LoadDifferences {
        path: [u8; 64],
        path_len: u8,
    },
    /// Staged human speech (`HUMAN_TALK` 132, `C_program.cpp:5230-5252`).
    HumanTalk {
        actor: Option<ActorReferenceId>,
        speech_id: u32,
        kind: i32,
    },
    /// An in-range empty frame still enables the compass with no destination.
    SetCompass {
        enabled: bool,
        target: Option<FrameReferenceId>,
    },
    /// Debug text / marker (`DEBUG_TEXT` 56, `[DEBUG_ME]` 236).
    DebugText {
        opcode: u32,
        text: [u8; 64],
        len: u8,
    },
    /// Console text ID (`CONSOLE_ADDTEXT` 217, `C_program.cpp:6173`).
    ConsoleAddText(u32),
    /// Mission number store (`SETMISSIONNUMBER` 85, `C_program.cpp:4293`).
    SetMissionNumber(i32),
    /// Model animation stop (`MODEL_STOPANIM` 125, `C_program.cpp:5153`).
    ModelStopAnim(FrameReferenceId),
    /// A resolved script order for the live C_entity action manager.
    EntityAction {
        actor: ActorReferenceId,
        action: ScriptEntityAction,
    },
    /// Entity waypoint move (`ENEMY_MOVE` 0x1000, `jp_ai_entity.cpp:9848`).
    EntityMove {
        actor: ActorReferenceId,
        node_id: i32,
        run: bool,
    },
    /// Entity AI state lock (`ENEMY_LOCKSTATE` 0x1026, `jp_ai_entity.cpp:11156`).
    EntityLockState {
        actor: ActorReferenceId,
        state: u32,
        substate: u32,
        lock_mode: u8,
        time_bits: u32,
    },
    /// Entity AI group creation (`ENEMY_GROUP_NEW` 0x102a, `jp_ai_entity.cpp:11264`).
    EntityGroupNew {
        actor: ActorReferenceId,
        float_register: usize,
    },
    /// Entity look-at target (`ENEMY_LOOKTO` 0x1003, `jp_ai_entity.cpp:9956`).
    EntityLookTo {
        actor: ActorReferenceId,
        target: Option<ScriptLookTarget>,
    },
    /// Entity AI group membership (`ENEMY_GROUP_ADD` 0x102b, `jp_ai_entity.cpp:11294`).
    EntityGroupAdd {
        actor: ActorReferenceId,
        group_id: u32,
        member: Option<ActorReferenceId>,
        priority: i32,
    },
    /// Entity car-approach and seat intent (`ENEMY_MOVE_TO_CAR` 0x100b, `jp_ai_entity.cpp:10228`).
    EntityMoveToCar {
        actor: ActorReferenceId,
        car: Option<ActorReferenceId>,
        seat: i32,
        run: bool,
    },
    /// Weather system reset (`WEATHER_RESET` 207, `C_program.cpp:6064`).
    WeatherReset,
    /// Weather system parameter write (`WEATHER_SETPARAM` 208, `C_program.cpp:6068`).
    WeatherSetParam {
        param: i32,
        value_bits: u32,
    },
    /// Car invulnerability toggle (`CAR_UNBREAKABLE` 348, `C_program.cpp:8013`).
    CarUnbreakable {
        car: ActorReferenceId,
        unbreakable: bool,
    },
    /// Car full repair (`CAR_REPAIR` 376, `C_program.cpp:8342`).
    CarRepair {
        car: ActorReferenceId,
    },
    /// Entity door entry intent (`ENEMY_ENTER_DOOR` 0x1013, `jp_ai_entity.cpp:10402`).
    EntityEnterDoor {
        actor: ActorReferenceId,
        door: Option<ActorReferenceId>,
        close: bool,
    },
    /// Entity move-to-frame job (`ENEMY_MOVE_TO_FRAME` 0x101c, `jp_ai_entity.cpp:10922`).
    EntityMoveToFrame {
        actor: ActorReferenceId,
        frame: Option<FrameReferenceId>,
        distance_bits: u32,
        run: bool,
    },
    /// Entity run-closer-to job (`ENEMY_ACTION_RUNCLOSERTO` 0x1019, `jp_ai_entity.cpp:10812`).
    EntityRunCloserTo {
        actor: ActorReferenceId,
        target: Option<ActorReferenceId>,
        min_dist_bits: u32,
        max_dist_bits: u32,
    },
    /// Entity step-away job (`ENEMY_ACTION_STEPAWAY` 0x1021, `jp_ai_entity.cpp:11051`).
    EntityStepAway {
        actor: ActorReferenceId,
        target: Option<ActorReferenceId>,
    },
    /// Entity strafe job (`ENEMY_ACTION_STRAFE` 0x1022, `jp_ai_entity.cpp:11085`).
    EntityStrafe {
        actor: ActorReferenceId,
        time_bits: u32,
        flags: u32,
    },
    /// Entity jump job (`ENEMY_ACTION_JUMP` 0x1023, `jp_ai_entity.cpp:11111`).
    EntityJump {
        actor: ActorReferenceId,
        flags: u32,
    },
    /// Human mortality latch (`HUMAN_CANDIE` 352, `C_program.cpp:7470`).
    HumanCanDie {
        actor: Option<ActorReferenceId>,
        can_die: bool,
    },
    /// Human look-at-actor intent (`HUMAN_LOOKTOACTOR` 82, `C_program.cpp:4197`).
    HumanLookToActor {
        actor: ActorReferenceId,
        target: Option<ActorReferenceId>,
    },
    /// Vehicle commands run synchronously, including in global subroutines.
    Vehicle(ScriptVehicleCommand),
    /// Clear queued cutscene recording actor bindings (`RECCLEAR` 42).
    RecClear,
    /// Queue an actor binding for the next `RECLOAD` (`RECADDACTOR` 43).
    RecAddActor {
        actor: ActorReferenceId,
        name: [u8; 48],
        name_len: u8,
    },
    /// Load a partial actor recording file (`RECLOAD` 44).
    RecLoad {
        name: [u8; 48],
        name_len: u8,
    },
    /// Load and start a full cutscene recording (`RECLOADFULL` 45).
    RecLoadFull {
        name: [u8; 48],
        name_len: u8,
    },
    /// Stop and unload the active cutscene recording (`RECUNLOAD` 47).
    RecUnload,
    /// Standalone PlayLogo call, separate from the optional recorder movie.
    PlayAviIntro,
    /// Begin a dialogue camera session (`DIALOG_BEGIN` 78).
    DialogBegin {
        left_actor: Option<ActorReferenceId>,
        right_actor: Option<ActorReferenceId>,
        raw: [i32; 2],
    },
    /// End the active dialogue camera session (`DIALOG_END` 79).
    DialogEnd,
    /// Switch dialogue camera focus/mode (`DIALOG_CAMSWITCH` 80).
    DialogCamSwitch {
        actor: Option<ActorReferenceId>,
        mode: i32,
    },
    /// Lightmap level switch on a lit visual or sector (`SETLMLEVEL` 31,
    /// `C_program.cpp:3600-3617`).
    SetLmLevel {
        frame: FrameReferenceId,
        level: i32,
    },
    /// Disable all collisions bound to a frame (`DISABLECOLLS` 104,
    /// `C_program.cpp:4675-4687`).
    DisableColls {
        frame: FrameReferenceId,
    },
    /// Remove a companion wingman HUD indicator (`WINGMAN_DELINDICATOR` 123,
    /// `C_program.cpp:5072-5097`).
    WingmanDelIndicator {
        actor: ActorReferenceId,
        slot: i32,
    },
    /// Swap a human actor's model / disguise (`HUMAN_CHANGEMODEL` 128,
    /// `C_program.cpp:5164-5172`). Full 63-byte name is also available via
    /// [`RuntimeView::human_change_model_name`].
    HumanChangeModel {
        actor: ActorReferenceId,
        name: [u8; 48],
        name_len: u8,
    },
    /// Queue a human actor onto the game's deferred death list (`HUMAN_DEATH`
    /// 131, `C_program.cpp:5187-5195`, `C_game::DeathActorAdd`).
    HumanDeath {
        actor: ActorReferenceId,
    },
    /// Reset a car's linear speed in m/s (`CAR_SETSPEED` 148,
    /// `C_program.cpp:6178-6195`; script km/h divided by `3.6`).
    CarSetSpeed {
        car: ActorReferenceId,
        speed_mps_bits: u32,
    },
    /// Force a human out of their car at `frame` (`HUMAN_FROMCAR` 170,
    /// `C_program.cpp:5647-5670`).
    HumanFromCar {
        human: ActorReferenceId,
        frame: FrameReferenceId,
    },
    /// Query active police pursuer count (`GET_PM_NUMPREDATORS` 178,
    /// `C_program.cpp:6212-6227`, `C_shvestky::PocetNasranych`).
    GetPoliceNumPredators {
        human: u32,
        float_register: usize,
    },
    /// Set shootable fuel-tank hit count on a car (`SETTANKHITCOUNT` 191,
    /// `C_program.cpp:5852-5859`).
    SetTankHitCount {
        car: ActorReferenceId,
        count: i32,
    },
    /// Remove a temporary dynamic physical object by frame
    /// (`DESTROY_PHYSICALOBJECT` 206, `C_program.cpp:7480-7497`).
    DestroyPhysicalObject {
        frame: FrameReferenceId,
    },
    /// Stop active speech/dialogue on a human (`HUMAN_STOPTALK` 224,
    /// `C_program.cpp:6374-6384`, `C_game::DeathHumanTalk`).
    HumanStopTalk {
        actor: ActorReferenceId,
    },
    /// Toggle player car-damage HUD bar (`CARDAMAGEVISIBLE` 235,
    /// `C_program.cpp:6542-6556`).
    CarDamageVisible(bool),
    /// Disband an AI squad group (`GROUP_DISBAND` 385,
    /// `C_program.cpp:8430-8503`).
    GroupDisband {
        group_id: u32,
    },
    /// Fleeing-driver chase order (`ENEMY_CAR_ESCAPE` 0x100d,
    /// `jp_ai_entity.cpp:8213-8263, 10213-10259`).
    EntityCarEscape {
        actor: ActorReferenceId,
        car: ActorReferenceId,
        target: ActorReferenceId,
        destination: FrameReferenceId,
        stop: bool,
        speed_bits: u32,
        dist_bits: u32,
        factor_bits: u32,
    },
    /// Direct AI state transition (`ENTITY_SETSTATE` 0x1025,
    /// `jp_ai_entity.cpp:8704-8758, 11148-11155`).
    EntitySetState {
        actor: ActorReferenceId,
        state: u32,
        substate: u32,
        time_bits: u32,
    },
    /// Block a web-path checkpoint node and incoming connections
    /// (`ENTITY_BLOCK_CHECKPOINT` 0x1030, `jp_ai_entity.cpp:8940-8952, 11350-11367`).
    EntityBlockCheckpoint {
        actor: ActorReferenceId,
        node_id: u16,
    },
    /// Register a car with an AI squad group (`ENEMY_GROUP_ADDCAR` 0x1036,
    /// `jp_ai_entity.cpp:9055-9076, 11583-11600`).
    EntityGroupAddCar {
        actor: ActorReferenceId,
        group_id: u32,
        car: ActorReferenceId,
        factor_bits: u32,
    },
    /// Alert an entity and its AI squad group that `target` is attacking
    /// (`ENEMY_GROUP_CHCIPNI_HAJZLE` 0x1037, `jp_ai_entity.cpp:9077-9090, 11601-11619`).
    EntityGroupChcipniHajzle {
        actor: ActorReferenceId,
        group_id: u32,
        target: ActorReferenceId,
    },
    /// Grouped setpiece, chapter, and mode script action (M62-A).
    SetpieceOp {
        op: SetpieceOpKind,
        target: SetpieceTarget,
        arg0: i32,
        arg1: i32,
        arg2_bits: u32,
    },
    /// Register an NPC kill event listener (`CMD_SETNPCKILLEVENT` 342,
    /// `C_program.cpp:1214-1231, 7903-7915`). `name[..name_len]` holds the
    /// unquoted ASCII pattern (raw token <= 31 bytes, zero truncation).
    SetNpcKillEvent {
        actor: ActorReferenceId,
        event_id: i32,
        name: [u8; 32],
        name_len: u8,
    },
    /// Cross-script register write (`SET_REMOTE_FLOAT` 230,
    /// `SET_REMOTE_FRAME` 231, `SET_REMOTE_ACTOR` 232; `C_program.cpp:6457-6517`).
    RemoteRegisterWrite {
        target: ActorReferenceId,
        remote_reg: i32,
        value: RemoteRegisterValue,
    },
    /// Apply an external physics impulse to a `C_box_new` (`ACTOR_BOX_NEW` = 35)
    /// (`CMD_PHOBJ_IMPULS` 349, `C_program.cpp:8021-8034`).
    /// `point_bits` = application point (`flt[p1..p1+3]`, 2nd arg to `ExternalImpuls`);
    /// `impulse_bits` = impulse vector (`flt[p2..p2+3]`, 1st arg to `ExternalImpuls`).
    PhObjImpuls {
        actor: ActorReferenceId,
        point_bits: [u32; 3],
        impulse_bits: [u32; 3],
    },
}

/// The race loop suspends the issuing instruction until the live race has
/// returned. Only the original program may write the saved result register.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MissionRacePoll {
    Waiting,
    Finished,
    Write { register: u32, result: u32 },
}

pub trait RuntimeBackend {
    fn poll_mission_race(
        &mut self,
        _owner: Option<ActorReferenceId>,
        _pc: u32,
        _register: Option<u32>,
    ) -> Result<MissionRacePoll, RuntimeError> {
        Err(RuntimeError::Domain("mission race owner unavailable"))
    }

    /// Resolve the game player at dispatch for holstering and the implicit
    /// garage target. A missing game binding differs from an empty player slot.
    fn script_player(&self) -> Result<Option<ActorReferenceId>, RuntimeError> {
        Err(RuntimeError::Domain("script player owner unavailable"))
    }

    /// A displaced item is still owned by the actor until the mission
    /// consumes this command's suffix of the pending list.
    fn drop_script_items(
        &mut self,
        _human: ActorReferenceId,
        _first: usize,
    ) -> Result<(), RuntimeError> {
        Err(RuntimeError::Domain("script weapon drop owner unavailable"))
    }

    fn script_player_controls(&mut self, locked: bool) -> Result<(), RuntimeError> {
        self.lookup_world()
            .and_then(|world| world.set_player_controls_locked(locked))
            .map_err(RuntimeError::Lookup)
    }

    fn script_frame_set_on(
        &mut self,
        frame: FrameReferenceId,
        on: bool,
    ) -> Result<(), RuntimeError> {
        self.lookup_world()
            .and_then(|world| world.set_frame_on(frame, on))
            .map(|_| ())
            .map_err(RuntimeError::Lookup)
    }

    /// Detached lookup backends own the core switch. Live sessions also
    /// supply the camera, frame placements, projectors and shadow lists.
    fn execute_frame_set_on(
        &mut self,
        world: &mut dyn RuntimeLookupWorld,
        frame: FrameReferenceId,
        on: bool,
    ) -> Result<(), RuntimeError> {
        world
            .set_frame_on(frame, on)
            .map(|_| ())
            .map_err(RuntimeError::Lookup)
    }

    fn script_indicators_mut(&mut self) -> Option<&mut crate::indicators::IndicatorsState> {
        None
    }

    fn interrupt_player_theft(
        &mut self,
        _player: ActorReferenceId,
        _human: &mut crate::human_actor::HumanState,
        _arena: &mut crate::model_loading::ModelArena,
    ) -> Result<(), String> {
        Err("player theft session unavailable".into())
    }

    fn script_garage(
        &mut self,
        _command: ScriptGarageCommand,
    ) -> Result<ScriptGarageResult, RuntimeError> {
        Err(RuntimeError::Domain("garage script owner unavailable"))
    }

    fn script_gun_shop(
        &mut self,
        _call: &ScriptGunShopCall,
    ) -> Result<GunShopStatus, RuntimeError> {
        Err(RuntimeError::Domain("gun shop script owner unavailable"))
    }

    /// Hold CHANGE_MISSION at its current instruction while the game's
    /// player-caught latch is set. Backends without a player cannot be caught.
    fn mission_change_blocked(&self) -> bool {
        false
    }

    /// Only the gameplay dispatcher can return the leased program to its
    /// actor and lend the whole session to a potentially reentrant death.
    fn supports_scripted_death(&self) -> bool {
        false
    }

    fn supports_difference_loading(&self) -> bool {
        false
    }

    /// Session effects borrow the live world before NextCommand. Detached
    /// consumers retain the ordinary recorder effect queue.
    fn supports_recording_session(&self) -> bool {
        false
    }

    /// Only the live session can release the world and synchronously run
    /// the victims' scripts. Record-only backends still observe Vehicle.
    fn supports_car_explosion_session(&self) -> bool {
        false
    }

    fn execute_recording(
        &mut self,
        _world: ScriptObjectWorld<'_>,
        _fields: RuntimeView<'_>,
        _command: RuntimeEffect,
    ) -> Result<(), String> {
        Err("script recording owner unavailable".into())
    }

    fn execute_mission_stack(
        &mut self,
        _world: &mut crate::actor_world::ActorWorld,
        _fields: RuntimeView<'_>,
        _command: ScriptStackCommand,
    ) -> Result<(), String> {
        Err("mission stack owner unavailable".into())
    }

    fn execute_mission_change(
        &mut self,
        _world: &mut crate::actor_world::ActorWorld,
        _arena: &mut crate::model_loading::ModelArena,
        _owner: Option<ActorReferenceId>,
        _mission: &[u8],
        _entry: &[u8],
        _speed: f32,
    ) -> Result<(), String> {
        Err("mission transition owners unavailable".into())
    }

    fn script_control(&mut self, _command: ScriptControl<'_>) -> Result<(), RuntimeError> {
        Err(RuntimeError::Domain("script control world unavailable"))
    }

    fn script_officer_arrest(
        &mut self,
        _officer: ActorReferenceId,
        _active: ScriptEventProgram<'_>,
    ) -> Result<(), RuntimeError> {
        Err(RuntimeError::Domain("officer arrest world unavailable"))
    }

    fn execute_officer_arrest(
        &mut self,
        _world: &mut crate::actor_world::ActorWorld,
        _arena: &mut crate::model_loading::ModelArena,
        _officer: ActorReferenceId,
        _active: ScriptEventProgram<'_>,
    ) -> Result<(), String> {
        Err("officer arrest owners unavailable".into())
    }

    fn execute_script_control(
        &mut self,
        _world: &mut crate::actor_world::ActorWorld,
        _arena: &mut crate::model_loading::ModelArena,
        _command: ScriptControl<'_>,
    ) -> Result<(), String> {
        Err("script control owners unavailable".into())
    }

    fn script_drive(
        &mut self,
        _owner: ActorReferenceId,
        _car: ActorReferenceId,
        _order: ScriptDriveOrder,
    ) -> Result<ScriptDriveStatus, RuntimeError> {
        Err(RuntimeError::Domain("script drive world unavailable"))
    }

    fn execute_script_drive(
        &mut self,
        _world: &mut crate::actor_world::ActorWorld,
        _arena: &mut crate::model_loading::ModelArena,
        _owner: ActorReferenceId,
        _car: ActorReferenceId,
        _order: ScriptDriveOrder,
    ) -> Result<ScriptDriveStatus, String> {
        Err("script chase manager unavailable".into())
    }

    fn script_human_action(
        &mut self,
        _actor: ActorReferenceId,
        _action: ScriptHumanAction<'_>,
    ) -> Result<(), RuntimeError> {
        Err(RuntimeError::Domain("script human world unavailable"))
    }

    fn execute_human_action(
        &mut self,
        _world: &mut crate::actor_world::ActorWorld,
        _arena: &mut crate::model_loading::ModelArena,
        _actor: ActorReferenceId,
        _action: ScriptHumanAction<'_>,
    ) -> Result<(), String> {
        Err("script human action session unavailable".into())
    }

    fn script_move_in_progress(&mut self, _actor: ActorReferenceId) -> Result<bool, RuntimeError> {
        Err(RuntimeError::Domain("script movement world unavailable"))
    }

    fn script_car_use(
        &mut self,
        _actor: ActorReferenceId,
        _pc: u32,
        _request: ScriptCarUse,
    ) -> Result<ScriptCarStep, RuntimeError> {
        Err(RuntimeError::Domain("USECAR world unavailable"))
    }

    fn check_script_car_use(
        &mut self,
        _world: &mut crate::actor_world::ActorWorld,
        _arena: &mut crate::model_loading::ModelArena,
        _actor: ActorReferenceId,
        _pc: u32,
        _request: ScriptCarUse,
    ) -> Result<ScriptCarStep, String> {
        Err("USECAR session unavailable".into())
    }

    fn poll_event_job(
        &mut self,
        _actor: ActorReferenceId,
        _pc: u32,
    ) -> Result<ScriptJobPoll, RuntimeError> {
        Err(RuntimeError::Domain("script event job owner unavailable"))
    }

    fn script_human_seat_index(
        &mut self,
        _actor: ActorReferenceId,
    ) -> Result<Option<i32>, RuntimeError> {
        Err(RuntimeError::Domain("script human seat owner unavailable"))
    }

    fn script_door_state(&mut self, _actor: ActorReferenceId) -> Result<Option<u32>, RuntimeError> {
        Err(RuntimeError::Domain("script door state owner unavailable"))
    }

    fn script_car_seat_count(
        &mut self,
        _actor: ActorReferenceId,
    ) -> Result<Option<usize>, RuntimeError> {
        Err(RuntimeError::Domain(
            "script car seat count owner unavailable",
        ))
    }

    fn execute_entity_action(
        &mut self,
        _world: &mut crate::actor_world::ActorWorld,
        _arena: &mut crate::model_loading::ModelArena,
        _actor: ActorReferenceId,
        _pc: u32,
        _action: ScriptEntityAction,
    ) -> Result<(), String> {
        Err("script entity action session unavailable".into())
    }

    fn script_box_command(&mut self, _command: ScriptBoxCommand<'_>) -> Result<(), RuntimeError> {
        Err(RuntimeError::Domain("script box world unavailable"))
    }

    fn execute_box_command(
        &mut self,
        _world: ScriptObjectWorld<'_>,
        _command: ScriptBoxCommand<'_>,
    ) -> Result<(), String> {
        Err("script box placement session unavailable".into())
    }

    fn execute_scene_object(
        &mut self,
        _world: ScriptObjectWorld<'_>,
        _command: ScriptObjectCommand,
        _registers: Option<ProgramActorRegisters<'_>>,
    ) -> Result<(), String> {
        Err("script scene object session unavailable".into())
    }

    /// A session needs the live actor and frame owners at the command.
    /// Record-only backends still observe the original scalar effect.
    fn execute_traffic_visibility(
        &mut self,
        _world: &mut dyn RuntimeLookupWorld,
        visible: bool,
        fields: RuntimeView<'_>,
        published: Option<&ScalarParameter>,
    ) -> Result<(), String> {
        self.effect(
            fields,
            RuntimeEffect::SetCityTrafficVisible(visible),
            published,
        )
    }

    /// Recording backends retain the ordinary effect. Session backends
    /// borrow the scene at this instruction, after any earlier callbacks.
    fn execute_light_cache(
        &mut self,
        _world: &mut dyn RuntimeLookupWorld,
        fields: RuntimeView<'_>,
        published: Option<&ScalarParameter>,
    ) -> Result<(), String> {
        self.effect(fields, RuntimeEffect::UseLightCache, published)
    }

    fn execute_presentation(
        &mut self,
        _world: ScriptPresentationWorld<'_>,
        _fields: RuntimeView<'_>,
        _command: ScriptPresentationCommand,
    ) -> Result<(), String> {
        Err("script presentation session unavailable".into())
    }

    /// The lookup adapter lends the live mission actors and arena for this
    /// instruction. The backend supplies the session's remaining owners.
    fn execute_vehicle(
        &mut self,
        _world: &mut crate::actor_world::ActorWorld,
        _arena: &mut crate::model_loading::ModelArena,
        _command: ScriptVehicleCommand,
    ) -> Result<(), String> {
        Err("script vehicle session unavailable".into())
    }

    /// A retained shared stream; absent owners fail only when RND reaches a draw.
    fn random_source(&self) -> Option<GameRandomSource> {
        None
    }

    /// Bind a live game clock at Init. Allocation-only backends may omit it;
    /// reached time operations refuse rather than invent program-local time.
    fn game_clock(&self) -> Option<GameClockSource> {
        None
    }
    /// Whether this backend owns cutscene (`RECCLEAR`..`RECUNLOAD`) and
    /// dialogue camera (`DIALOG_BEGIN`..`DIALOG_CAMSWITCH`) effect staging.
    fn supports_cutscene_and_dialog_effects(&self) -> bool {
        false
    }
    /// Whether a cutscene recording is currently playing (polled by `RECWAITFOREND`).
    fn cutscene_is_playing(&self) -> bool {
        false
    }
    /// Read before the frame bank, including when a low setting suppresses
    /// the command. Allocation-only backends need not install mission options.
    fn particles_option(&self) -> Option<i32> {
        None
    }
    fn set_traffic_sector_sound(&mut self, _name: &[u8]) -> Result<(), RuntimeError> {
        Err(RuntimeError::Domain(
            "traffic sector sound owner unavailable",
        ))
    }
    /// `CMD_FINDNEARACTOR` (`116`, `C_program.cpp:4895-4924`).
    fn script_find_near_actor(
        &mut self,
        _source: ActorReferenceId,
        _actor_type: i32,
        _exclude: Option<ActorReferenceId>,
    ) -> Result<Option<ActorReferenceId>, RuntimeError> {
        Ok(None)
    }
    /// `CMD_FRM_GETPOS` (`249`, `C_program.cpp:6674-6689`).
    fn script_frame_local_pos(
        &mut self,
        _frame: FrameReferenceId,
    ) -> Result<[f32; 3], RuntimeError> {
        Ok([0.0; 3])
    }
    /// `CMD_FRM_GETWORLDPOS` (`256`, `C_program.cpp:7324-7334`).
    fn script_frame_world_pos(
        &mut self,
        frame: FrameReferenceId,
    ) -> Result<[f32; 3], RuntimeError> {
        match self.lookup_world() {
            Ok(world) => match world.frame_world_position(frame) {
                Ok(pos) => Ok(pos),
                Err(crate::script_lookup::LookupError::UnsupportedWorldBackend) => Ok([0.0; 3]),
                Err(error) => Err(RuntimeError::Lookup(error)),
            },
            Err(crate::script_lookup::LookupError::UnsupportedWorldBackend) => Ok([0.0; 3]),
            Err(error) => Err(RuntimeError::Lookup(error)),
        }
    }
    /// `CMD_ISPOINTINAREA` (`323`, `C_program.cpp:7637-7655`). Returns `None`
    /// when `frame` is not `FrameKind::Area` (leaving the destination float
    /// register untouched), or `Some(inside)` after testing.
    fn script_is_point_in_area(
        &mut self,
        _frame: FrameReferenceId,
        _point: [f32; 3],
    ) -> Result<Option<bool>, RuntimeError> {
        Ok(None)
    }
    /// `CMD_GETACTIVECAMERA` (`324`, `C_program.cpp:7598-7605`).
    fn script_active_camera(&mut self) -> Result<Option<FrameReferenceId>, RuntimeError> {
        Ok(None)
    }
    /// `CMD_ENTITY_GETSTATE` (`0x101d`, `jp_ai_entity.cpp:10957-10982`).
    /// Defaults to querying `lookup_world().entity_ai_state(actor)` or `0`.
    fn enemy_state(&mut self, actor: ActorReferenceId) -> Result<u32, RuntimeError> {
        match self.lookup_world() {
            Ok(world) => Ok(world.entity_ai_state(actor).ok().flatten().unwrap_or(0)),
            Err(_) => Ok(0),
        }
    }
    /// `CMD_ENTITY_WATCH` (`0x1035`, `jp_ai_entity.cpp:11411-11581`).
    /// Defaults to `Ok(false)` for mock backends; wired via `RuntimeLookupWorld`
    /// in live gameplay.
    fn enemy_can_see(
        &mut self,
        _observer: ActorReferenceId,
        _target: ActorReferenceId,
        _max_dist: f32,
        _fov_cos: f32,
    ) -> Result<bool, RuntimeError> {
        Ok(false)
    }
    /// `CMD_FRM_ISON` (`16`, `C_program.cpp:8602-8612`).
    fn script_frame_is_on(&mut self, _frame: FrameReferenceId) -> Result<bool, RuntimeError> {
        Ok(false)
    }
    /// `CMD_AIRPLANE_ISDESTROYED` (`145`, `C_program.cpp:5383-5390`).
    /// Returns `Some(destroyed)` when `actor` is `ACTOR_AIRPLANE`, or `None`
    /// to preserve the destination float register.
    fn script_airplane_is_destroyed(
        &mut self,
        _actor: ActorReferenceId,
    ) -> Result<Option<bool>, RuntimeError> {
        Ok(None)
    }
    /// `CMD_WAGON_GETLASTNODE` (`161`, `C_program.cpp:5556-5564`).
    /// Returns `Some(last_node)` when `actor` is `ACTOR_WAGON`, or `None`
    /// to preserve the destination float register.
    fn script_wagon_last_node(
        &mut self,
        _actor: ActorReferenceId,
    ) -> Result<Option<i32>, RuntimeError> {
        Ok(None)
    }
    /// `CMD_CAR_INWATER` (`203`, `C_program.cpp:6010-6018`).
    /// Returns `Some(in_water)` when `actor` is `ACTOR_CAR`, or `None`
    /// to preserve the destination float register.
    fn script_car_in_water(
        &mut self,
        _actor: ActorReferenceId,
    ) -> Result<Option<bool>, RuntimeError> {
        Ok(None)
    }
    /// `CMD_ACTOR_DUPLICATE` (`219`, `C_program.cpp:6246-6300`).
    /// Duplicates a model actor (with `"D"` suffix) into a temporary actor
    /// (`ACTOR_ACTOR` when `plain_actor`, else the source actor's type).
    fn script_actor_duplicate(
        &mut self,
        _source: ActorReferenceId,
        _plain_actor: bool,
    ) -> Result<Option<ActorReferenceId>, RuntimeError> {
        Ok(None)
    }
    /// `CMD_HUMAN_HAVEBOX` (`222`, `C_program.cpp:6335-6359`).
    /// Returns `None` for non-humans (preserving float registers), `Some(None)`
    /// for a human carrying no box, or `Some(Some(box_index))` when carrying.
    fn script_human_have_box(
        &mut self,
        _actor: ActorReferenceId,
    ) -> Result<Option<Option<i32>>, RuntimeError> {
        Ok(None)
    }
    /// `CMD_CTRL_READ` (`297`, `pressed = false`) and `CMD_CTRL_READEX` (`298`,
    /// `pressed = true`, `CONTROLS_PRESSED`) (`C_program.cpp:7379-7406`).
    fn script_ctrl_read(&mut self, _control_id: i32, _pressed: bool) -> Result<f32, RuntimeError> {
        Ok(0.0)
    }
    /// `CMD_FRAMEISTELEPHONE` (`314`, `C_program.cpp:7556-7563`).
    fn script_frame_is_telephone(
        &mut self,
        _frame: FrameReferenceId,
    ) -> Result<bool, RuntimeError> {
        Ok(false)
    }
    /// `CMD_PUMPER_CANWORK` (`384`, `C_program.cpp:8504-8511`, `C_pumper::ScriptCanPump`):
    /// returns `1` (can pump), `0` (in panic), or `-1` (no pumper with `pumper_id`).
    fn script_pumper_can_work(&mut self, _pumper_id: u32) -> Result<i32, RuntimeError> {
        Ok(-1)
    }
    /// `CMD_POCZKURVENYCHBEDENCAR` (`390`, `C_program.cpp:8552-8564`).
    /// Returns `Some(count)` when `car` is `ACTOR_CAR`, or `None` to preserve
    /// the destination float register.
    fn script_car_box_count(
        &mut self,
        _car: ActorReferenceId,
        _group_id: i32,
    ) -> Result<Option<i32>, RuntimeError> {
        Ok(None)
    }
    /// `CMD_HUMAN_GETACTANIMID` (`391`, `C_program.cpp:8580-8593`).
    /// Returns `Some(anim_id)` for `ACTOR_PLAYER | ACTOR_ENTITY`, or `None` to
    /// preserve the destination float register.
    fn script_human_act_anim_id(
        &mut self,
        _actor: ActorReferenceId,
    ) -> Result<Option<i32>, RuntimeError> {
        Ok(None)
    }
    /// `CMD_ISVALIDTAXIPASSENGER` (`394`, `C_program.cpp:8646-8653`).
    fn script_is_valid_taxi_passenger(&mut self) -> Result<bool, RuntimeError> {
        Ok(false)
    }
    /// `CMD_SOUND_GETVOLUME` (`325`, `C_program.cpp:7656-7664`): returns
    /// `Some(volume)` when `frame` is a live `FRAME_SOUND`, or `None` to leave
    /// the destination float register untouched.
    fn script_sound_volume(
        &mut self,
        _frame: FrameReferenceId,
    ) -> Result<Option<f32>, RuntimeError> {
        Ok(None)
    }
    /// `CMD_GETCARLINENUMFROMTABLE` (`381`, `C_program.cpp:8386-8398`): returns
    /// `Some(idx)` when `car` is `ACTOR_CAR`, or `None` to leave the destination
    /// float register untouched.
    fn script_car_table_line(
        &mut self,
        _car: ActorReferenceId,
    ) -> Result<Option<u32>, RuntimeError> {
        Ok(None)
    }
    /// `CMD_ENEMY_GETHOSTILESTATE` (`382`, `C_program.cpp:8400-8417`): returns
    /// `Some(true)` when `actor` is `ACTOR_ENTITY` whose base job is
    /// `AIACTION_NORMALFIGHT` in `NORMALFIGHT_STATE_WATCH`, `Some(false)` for
    /// any other `ACTOR_ENTITY`, or `None` for non-entities.
    fn script_enemy_hostile_state(
        &mut self,
        _actor: ActorReferenceId,
    ) -> Result<Option<bool>, RuntimeError> {
        Ok(None)
    }
    fn freeride_traffic_setup(&mut self) -> Result<(), RuntimeError> {
        Err(RuntimeError::Domain(
            "freeride traffic setup owner unavailable",
        ))
    }
    /// The current AIManager police board is separate from the traffic
    /// speed limits managed by POLICEMANAGER_SETSPEED.
    fn ai_police_mut(&mut self) -> Option<&mut crate::ai_manager::AiPoliceNastenka> {
        None
    }
    fn arm_detector_use(
        &mut self,
        _world: &mut crate::actor_world::ActorWorld,
        _arena: &mut crate::model_loading::ModelArena,
        _actor: ActorReferenceId,
        _action: i32,
        _in_sector: bool,
    ) -> Result<(), String> {
        Err("detector interaction owner unavailable".into())
    }
    fn police_manager(&self) -> Option<&crate::police_state::PoliceGameInitState> {
        None
    }
    fn police_manager_mut(&mut self) -> Option<&mut crate::police_state::PoliceGameInitState> {
        None
    }
    fn incoming_police_player(&self) -> Option<ActorReferenceId> {
        None
    }
    fn player_police_query(&mut self, _query: PlayerPoliceQuery) -> Result<bool, RuntimeError> {
        Err(RuntimeError::Domain(
            "player police query requires the mission world",
        ))
    }
    fn effect(
        &mut self,
        fields: RuntimeView<'_>,
        effect: RuntimeEffect,
        published: Option<&ScalarParameter>,
    ) -> Result<(), String>;
    /// The game's `act_state_changed` (C_game +0x10c, mafia-re c894500
    /// game/mission/game.h:458), which `C_actor::SetActState` (GAME
    /// 0x406da0) raises. Backends without a game owner lend none; a reached
    /// store then refuses instead of dropping the notification. A backend
    /// that owns the flag overrides this and both methods below (the
    /// defaults cannot borrow the flag and the lookup world at once).
    fn game_act_state_changed(&mut self) -> Option<&mut bool> {
        None
    }
    fn game_collision(&mut self) -> Option<&mut crate::game_collision::GameCollision> {
        None
    }
    fn script_test_line(
        &mut self,
        _origin: [f32; 3],
        _delta: [f32; 3],
    ) -> Result<Option<ScriptLineHit>, RuntimeError> {
        Err(RuntimeError::Domain(
            "COLL_TESTLINE requires a live collision world",
        ))
    }
    fn detector_erase_colls(
        &mut self,
        actor: ActorReferenceId,
    ) -> Result<(), crate::script_lookup::LookupError> {
        self.lookup_world()?.detector_erase_colls(actor, None)
    }
    fn detector_create_colls(
        &mut self,
        actor: ActorReferenceId,
        dynamic: bool,
    ) -> Result<(), crate::script_lookup::LookupError> {
        self.lookup_world()?
            .detector_create_colls(actor, dynamic, None)
    }
    /// `C_actor::SetActState` (GAME 0x406da0) on a resolved actor through the
    /// lookup world. The default lends no game flag, so a store that would
    /// run refuses; see [`Self::game_act_state_changed`].
    fn set_actor_act_state(
        &mut self,
        actor: ActorReferenceId,
        state: u32,
    ) -> Result<(), crate::script_lookup::LookupError> {
        self.lookup_world()?.set_actor_act_state(actor, state, None)
    }
    /// `C_program::SetEvent` (GAME 0x46cd90) on a resolved actor's program
    /// through the lookup world. The default lends no game flag, so it
    /// refuses whenever the closing `SetActState` could store; see
    /// [`Self::game_act_state_changed`].
    fn set_program_event(
        &mut self,
        actor: ActorReferenceId,
        event_id: i32,
    ) -> Result<bool, crate::script_lookup::LookupError> {
        self.lookup_world()?
            .set_program_event(actor, event_id, None)
    }
    fn script_register_source(
        &mut self,
        _actor: ActorReferenceId,
    ) -> Result<ScriptRegisterSource<'_>, RuntimeError> {
        Err(RuntimeError::Domain("script register owner unavailable"))
    }
    /// Only the live session can distinguish its suspended caller from
    /// an interrupted program that has already failed.
    fn suspended_session_command(&self, _actor: ActorReferenceId) -> Option<SessionCommand> {
        None
    }
    /// Required lookup world; allocation-only backends explicitly refuse lookup.
    fn lookup_world(
        &mut self,
    ) -> Result<&mut dyn crate::script_lookup::LookupWorldBackend, crate::script_lookup::LookupError>
    {
        Err(crate::script_lookup::LookupError::UnsupportedWorldBackend)
    }
    /// FINDACTOR diagnostic borrows the actual program state, including its owner.
    fn lookup_message_beep(
        &mut self,
        _fields: RuntimeView<'_>,
        _owner: &mut Option<ActorReferenceId>,
        _argument: i32,
    ) -> Result<(), crate::script_lookup::LookupError> {
        Err(crate::script_lookup::LookupError::Backend(
            "runtime lookup diagnostic unavailable".into(),
        ))
    }
    /// Named allocation/conversion/release uses the same required effect
    /// boundary. Backends may inspect its published payload by overriding this
    /// method; the default delegates, never manufactures effect success.
    fn name_parameter_effect(
        &mut self,
        fields: RuntimeView<'_>,
        effect: RuntimeEffect,
        _published: Option<&NameParameter>,
    ) -> Result<(), String> {
        self.effect(fields, effect, None)
    }
    /// Paired numeric parameters have their own actual instruction-owned payload.
    /// A default backend still observes the required allocation/conversion/free.
    fn pair_parameter_effect(
        &mut self,
        fields: RuntimeView<'_>,
        effect: RuntimeEffect,
        _published: Option<&PairParameter>,
    ) -> Result<(), String> {
        self.effect(fields, effect, None)
    }
    /// Event parameters have their own actual instruction-owned payload.
    /// A default backend still observes the required allocation/conversion/free.
    fn event_parameter_effect(
        &mut self,
        fields: RuntimeView<'_>,
        effect: RuntimeEffect,
        _published: Option<&EventParameter>,
    ) -> Result<(), String> {
        self.effect(fields, effect, None)
    }
    /// Mission flow parameters have their own actual instruction-owned payload.
    /// A default backend still observes the required allocation/conversion/free.
    fn mission_end_of_mission_effect(
        &mut self,
        fields: RuntimeView<'_>,
        effect: RuntimeEffect,
        _published: Option<&EndOfMissionParameter>,
    ) -> Result<(), String> {
        self.effect(fields, effect, None)
    }
    fn remaining_parameter_effect(
        &mut self,
        fields: RuntimeView<'_>,
        effect: RuntimeEffect,
        _published: Option<&RemainingParameter>,
    ) -> Result<(), String> {
        self.effect(fields, effect, None)
    }
    fn mission_change_mission_effect(
        &mut self,
        fields: RuntimeView<'_>,
        effect: RuntimeEffect,
        _published: Option<&ChangeMissionParameter>,
    ) -> Result<(), String> {
        self.effect(fields, effect, None)
    }
    /// HumanTalk parameters have their own actual instruction-owned payload.
    /// A default backend still observes the required allocation/conversion/free.
    fn human_talk_parameter_effect(
        &mut self,
        fields: RuntimeView<'_>,
        effect: RuntimeEffect,
        _published: Option<&HumanTalkParameter>,
    ) -> Result<(), String> {
        self.effect(fields, effect, None)
    }
    /// SetEvent parameters have their own actual instruction-owned payload.
    /// A default backend still observes the required allocation/conversion/free.
    fn set_event_parameter_effect(
        &mut self,
        fields: RuntimeView<'_>,
        effect: RuntimeEffect,
        _published: Option<&SetEventParameter>,
    ) -> Result<(), String> {
        self.effect(fields, effect, None)
    }
    /// Detector-signal parameters have their own actual instruction-owned payload.
    /// A default backend still observes the required allocation/conversion/free.
    fn detector_signal_parameter_effect(
        &mut self,
        fields: RuntimeView<'_>,
        effect: RuntimeEffect,
        _published: Option<&DetectorSignalParameter>,
    ) -> Result<(), String> {
        self.effect(fields, effect, None)
    }
    /// GetActorsDist parameters have their own actual instruction-owned payload.
    /// A default backend still observes the required allocation/conversion/free.
    fn getactorsdist_parameter_effect(
        &mut self,
        fields: RuntimeView<'_>,
        effect: RuntimeEffect,
        _published: Option<&GetActorsDistParameter>,
    ) -> Result<(), String> {
        self.effect(fields, effect, None)
    }
    /// HUMAN_SETPROPERTY/GETPROPERTY parameters have their own payload.
    /// A default backend still observes the required allocation/conversion/free.
    fn human_property_parameter_effect(
        &mut self,
        fields: RuntimeView<'_>,
        effect: RuntimeEffect,
        _published: Option<&HumanPropertyParameter>,
    ) -> Result<(), String> {
        self.effect(fields, effect, None)
    }
    /// Four-integer parameters have their own actual instruction-owned payload.
    /// A default backend still observes the required allocation/conversion/free.
    fn quad_parameter_effect(
        &mut self,
        fields: RuntimeView<'_>,
        effect: RuntimeEffect,
        _published: Option<&QuadParameter>,
    ) -> Result<(), String> {
        self.effect(fields, effect, None)
    }
    /// Act-state parameters have their own actual instruction-owned payload.
    /// A default backend still observes the required allocation/conversion/free.
    fn act_state_parameter_effect(
        &mut self,
        fields: RuntimeView<'_>,
        effect: RuntimeEffect,
        _published: Option<&ActStateParameter>,
    ) -> Result<(), String> {
        self.effect(fields, effect, None)
    }
    /// Block parameters have their own actual instruction-owned payload.
    /// A default backend still observes the required allocation/free.
    fn block_parameter_effect(
        &mut self,
        fields: RuntimeView<'_>,
        effect: RuntimeEffect,
        _published: Option<&BlockParameter>,
    ) -> Result<(), String> {
        self.effect(fields, effect, None)
    }
    /// Range parameters have their own actual instruction-owned payload.
    /// A default backend still observes the required allocation/conversion/free.
    fn ifflt_parameter_effect(
        &mut self,
        fields: RuntimeView<'_>,
        effect: RuntimeEffect,
        _published: Option<&IfFltParameter>,
    ) -> Result<(), String> {
        self.effect(fields, effect, None)
    }
    /// Control-flow parameters have their own actual instruction-owned payload.
    /// A default backend still observes the required allocation/conversion/free.
    fn flow_parameter_effect(
        &mut self,
        fields: RuntimeView<'_>,
        effect: RuntimeEffect,
        _published: Option<&FlowParameter>,
    ) -> Result<(), String> {
        self.effect(fields, effect, None)
    }
}
/// The live session must regain its actors before NewExplosion can invoke
/// Hit or a nested death program. A callback on the issuer itself can take
/// over its continuation before the explosion returns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScriptExplosion {
    pub(crate) source: ActorReferenceId,
    pub(super) pc: u32,
    pub(crate) range_bits: u32,
    pub(crate) power_bits: u32,
}

/// The register was resolved by Process. The target need not be the issuer.
/// Keep the binary32 result of the script operand, never a copy of the human.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScriptEnergyCommand {
    pub(crate) issuer: ActorReferenceId,
    pub(super) pc: u32,
    pub(crate) target: ActorReferenceId,
    pub(crate) change: ScriptEnergyChange,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ScriptEnergyChange {
    SetEnergy { stored_bits: u32 },
    PopCharacter,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScriptLoadDifferences {
    pub(crate) issuer: ActorReferenceId,
    pub(super) pc: u32,
}

impl ScriptLoadDifferences {
    pub(crate) fn path(self, program: &CProgram) -> Result<&[u8], RuntimeError> {
        SessionCommand::LoadDifferences(self).validate(program)?;
        let payload = program.runtime().unwrap().instructions.active()[self.pc as usize]
            .parameter
            .as_ref()
            .and_then(InstructionParameter::flow_parameter);
        match payload {
            Some(FlowParameter::QuotedName(Some(path))) => Ok(path),
            _ => Err(RuntimeError::Domain("LOADDIFFERENCES path unavailable")),
        }
    }
}

/// A synchronous instruction whose effects run outside the program lease.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionCommand {
    DriveDeath(ScriptDriveDeath),
    Explosion(ScriptExplosion),
    CarExplosion {
        issuer: ActorReferenceId,
        pc: u32,
        car: ActorReferenceId,
    },
    Energy(ScriptEnergyCommand),
    LoadDifferences(ScriptLoadDifferences),
    CallSubroutine {
        issuer: ActorReferenceId,
        pc: u32,
        name: [u8; 64],
        name_len: u8,
    },
}

impl SessionCommand {
    pub(crate) fn call_subroutine(
        issuer: ActorReferenceId,
        pc: u32,
        raw_name: &[u8],
    ) -> Option<Self> {
        if raw_name.is_empty() || raw_name.len() > 64 {
            return None;
        }
        let mut name = [0u8; 64];
        name[..raw_name.len()].copy_from_slice(raw_name);
        Some(Self::CallSubroutine {
            issuer,
            pc,
            name,
            name_len: raw_name.len() as u8,
        })
    }

    pub(crate) fn issuer(self) -> ActorReferenceId {
        match self {
            Self::DriveDeath(call) => call.issuer,
            Self::Explosion(call) => call.source,
            Self::CarExplosion { issuer, .. } => issuer,
            Self::Energy(call) => call.issuer,
            Self::LoadDifferences(call) => call.issuer,
            Self::CallSubroutine { issuer, .. } => issuer,
        }
    }

    pub(super) fn validate(self, program: &CProgram) -> Result<(), RuntimeError> {
        let (pc, opcode) = match self {
            Self::DriveDeath(call) => (call.pc, call.opcode),
            Self::Explosion(call) => (call.pc, 49),
            Self::CarExplosion { pc, .. } => (pc, 169),
            Self::LoadDifferences(call) => (call.pc, 68),
            Self::CallSubroutine { pc, .. } => (pc, 35),
            Self::Energy(call) => match call.change {
                ScriptEnergyChange::SetEnergy { .. } => (call.pc, 102),
                ScriptEnergyChange::PopCharacter => (call.pc, 216),
            },
        };
        if program.owner() != Some(self.issuer()) {
            return Err(RuntimeError::Domain("session instruction owner changed"));
        }
        if !program.runtime().is_some_and(|runtime| {
            runtime.stage == RuntimeStage::ProcessInterrupted
                && match runtime.session_event {
                    None => runtime.fields.program_counter() == pc,
                    Some((call, entry)) => {
                        call == self
                            && runtime.fields.program_counter() == entry
                            && runtime
                                .instructions
                                .active()
                                .get(entry as usize)
                                .is_some_and(|i| i.opcode == 73)
                    }
                }
                && runtime
                    .instructions
                    .active()
                    .get(pc as usize)
                    .is_some_and(|i| i.opcode == opcode)
        }) {
            return Err(RuntimeError::Domain("session instruction changed"));
        }
        Ok(())
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum RuntimeError {
    UnsupportedDerivedRuntime(ProgramVtable),
    Domain(&'static str),
    Effect(String),
    /// A required destructive callback may already have released backing.
    /// This is host uncertainty, not a reconstructed native poison field.
    DestructiveEffect {
        effect: RuntimeEffect,
        detail: String,
    },
    UnsupportedParameters(u32),
    Parameter(String),
    Compile(String),
    UnsupportedCommand(u32),
    DriveDeathRequiresSession(ScriptDriveDeath),
    ExplosionRequiresSession(ScriptExplosion),
    CarExplosionRequiresSession {
        issuer: Option<ActorReferenceId>,
        pc: u32,
        car: ActorReferenceId,
    },
    EnergyRequiresSession(ScriptEnergyCommand),
    LoadDifferencesRequiresSession(ScriptLoadDifferences),
    GlobalProgramOwnerUnavailable(String),
    Lookup(crate::script_lookup::LookupError),
    ReferenceCount(u32),
    Allocation,
    Scheduler(String),
}
