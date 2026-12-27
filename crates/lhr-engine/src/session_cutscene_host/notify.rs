//! Synchronous Game callbacks on the same actor that owns PlayStep or SetAnim.
#![forbid(unsafe_code)]

use super::{CpuMissionCacheMemory, MissionCaches, ModelArena, NoteOwners, SessionSetAnimBackend};
use crate::actor_world::get_frame_actor;
use crate::frame_callback::FrameCallbackToken;
use crate::frame_lookup::{find_child_frame, MAX_LOOKUP_VISITS};
use crate::frame_transform::FrameKey;
use crate::game_tail_helpers::SVector;
use crate::human_actor::{self as human, motion_notes::HumanNoteFields, HumanAnimationPlayback};
use crate::mission_options::{OPTION_HIGH, OPTION_MEDIUM};
use crate::model_animation_runtime::{ModelNote, ModelNoteSink};
use crate::native_precision::{add, mul, sub};
use lhr_assets::Installation;

pub(in crate::mission_load_session) struct NoteTick<'a, 'b> {
    pub(in crate::mission_load_session) owners: &'a mut NoteOwners<'b>,
    pub(in crate::mission_load_session) caches: &'a mut MissionCaches,
    pub(in crate::mission_load_session) cache_memory: &'a mut CpuMissionCacheMemory,
    pub(in crate::mission_load_session) installation: &'a Installation,
    machine: Option<&'a mut HumanAnimationPlayback>,
    fields: HumanNoteFields<'a>,
}

impl NoteOwners<'_> {
    pub(super) fn tick(
        &mut self,
        backend: &mut SessionSetAnimBackend<'_>,
        machine: Option<&mut HumanAnimationPlayback>,
        fields: HumanNoteFields<'_>,
        dt: i32,
    ) -> Result<(), String> {
        let mut sink = NoteTick {
            owners: self,
            caches: backend.caches,
            cache_memory: backend.cache_memory,
            installation: backend.installation,
            machine,
            fields,
        };
        backend
            .arena
            .tick_blended_model_with_notes(backend.model, dt, &mut sink)
            .map(|_| ())
            .map_err(|error| format!("model Tick({dt}): {error:?}"))
    }
}

fn world_pos(arena: &mut ModelArena, frame: FrameKey) -> Result<[f32; 3], String> {
    arena
        .frame_world_position(frame)
        .map_err(|error| format!("GetWorldPos: {error:?}"))
}

fn child(arena: &ModelArena, parent: FrameKey, name: &[u8]) -> Result<Option<FrameKey>, String> {
    find_child_frame(arena, parent, Some(name), 0xffff, MAX_LOOKUP_VISITS).map_err(|error| {
        format!(
            "FindChildFrame({}): {error:?}",
            String::from_utf8_lossy(name)
        )
    })
}

// mafia-re 2a0d9f5 game/actors/C_human.cpp:801-1086. Game.exe
// 0x56d130..0x56e370, REA ev_50efd7e68fdbe3b041620703257ff73f24076b4c54cbe545414d148c46440341.
// LLVM verified the actor and time gates, jump table and effect ordering.
impl ModelNoteSink for NoteTick<'_, '_> {
    fn on_note(&mut self, arena: &mut ModelArena, note: ModelNote) -> Result<(), String> {
        if note.token != FrameCallbackToken(human::HUMAN_NOTIFY_CALLBACK_ENTRY) {
            return Err(format!(
                "unowned animation callback {:?} on {:?}",
                note.token, note.frame
            ));
        }
        let actor = &self.owners.actor;
        if self.fields.runtime.notify_frame != Some(note.frame) {
            return Err(format!(
                "notify frame {:?} no longer belongs to the actor",
                note.frame
            ));
        }
        let parent = arena
            .links(note.frame)
            .map_err(|e| format!("notify GetParent: {e:?}"))?
            .parent
            .ok_or("notify frame has no parent")?;
        let Some(record) = get_frame_actor(arena, parent)? else {
            return Ok(());
        };
        let Some(owner) = arena
            .actor_data_record(record)
            .map_err(|e| format!("notify actor record: {e:?}"))?
        else {
            return Ok(());
        };
        if actor.owner != owner || actor.base.frame_id() != Some(arena.lookup_reference(parent)) {
            return Err(format!(
                "notify parent belongs to a different actor {owner:?}"
            ));
        }
        let sound_level = match actor.base.actor_type() {
            human::ACTOR_ENTITY => OPTION_HIGH,
            human::ACTOR_PLAYER => OPTION_MEDIUM,
            _ => return Ok(()),
        };
        match note.value {
            human::NOTE_STEP_R | human::NOTE_STEP_L => self.step(arena, note, sound_level),
            human::NOTE_FIRE_HOLD | human::NOTE_FIRE_RELEASE => {
                self.fields.fire(note.value == human::NOTE_FIRE_HOLD);
                Ok(())
            }
            human::NOTE_STAGE_BLEND_END => {
                let machine = self
                    .machine
                    .as_deref_mut()
                    .ok_or("stage blend has no animation machine")?;
                if machine.stage_blending {
                    machine.blend = if machine.blend_speed > 0.0 { 1.0 } else { 0.0 };
                }
                Ok(())
            }
            human::NOTE_FALL_LOWER | human::NOTE_FALL_UPPER => self.fall(arena, note.value),
            human::NOTE_CAR_SIT => {
                if self.owners.options.get_game_sounds() < sound_level {
                    return Ok(());
                }
                if self.fields.car.is_some() || self.fields.using_car.is_some() {
                    return Err("car sit needs the vehicle formula owner".into());
                }
                self.one_shot(arena, human::SOUND_CAR_SIT, None)
            }
            effect if effect == human::WEAPON_EFFECT_PUMP as u32 => self.pump(arena),
            effect
                if (human::WEAPON_EFFECT_OPEN..=human::WEAPON_EFFECT_NEW_CLIP)
                    .contains(&(effect as i32)) =>
            {
                if *self.fields.reload_effects {
                    return Err(format!("missing weapon reload effect owner for {effect}"));
                }
                Ok(())
            }
            human::NOTE_DOOR_OPEN
            | human::NOTE_DOOR_CLOSE
            | human::NOTE_WEAPON_TO_TARGET
            | human::NOTE_WEAPON_FROM_TARGET
            | human::NOTE_WEAPON_TO_LEFT_HAND
            | human::NOTE_WEAPON_TO_RIGHT_HAND
            | human::NOTE_CHANGE_WEAPON
            | human::NOTE_WEAPON_SOUND
            | human::NOTE_THROW
            | human::NOTE_POLICE_SCREAM_1
            | human::NOTE_POLICE_SCREAM_2
            | human::NOTE_POLICE_SCREAM_3
            | human::NOTE_SCREAM_88 => Err(format!(
                "missing human effect owner for note {}",
                note.value
            )),
            // The native default table entry returns directly (0x56e29b).
            _ => Ok(()),
        }
    }
}

impl NoteTick<'_, '_> {
    // mafia-re 2a0d9f5 game/actors/C_human.cpp:812-860. The distance and
    // quality gates cover the sample only. AI hears the notify joint.
    fn step(&mut self, arena: &mut ModelArena, note: ModelNote, level: i32) -> Result<(), String> {
        let Some(volume) = self
            .fields
            .begin_step(|| self.owners.game.get_game_time() as u32)
        else {
            return Ok(());
        };
        let root = self.owners.actor.model.root();
        if self.owners.options.get_game_sounds() >= level {
            if let Some(sound) = self.fields.runtime.step_sound {
                let material = self.fields.runtime.ground_material;
                let table_id = self
                    .owners
                    .definitions
                    .material_step_sound(material)
                    .ok_or_else(|| format!("missing step material {material}"))?;
                if table_id != 0 {
                    let position = world_pos(arena, root)?;
                    let scene = self.owners.actor.scene.ok_or("step has no active scene")?;
                    let camera = arena
                        .scene_active_camera(scene)
                        .map_err(|e| format!("step camera: {e:?}"))?
                        .ok_or("step has no active camera")?;
                    let eye = world_pos(arena, camera.frame())?;
                    // PC24 products in the order used at Game.exe 0x56d2fd.
                    let d = |i: usize| sub(eye[i], position[i]);
                    let [x, y, z] = [d(0), d(1), d(2)];
                    if add(add(mul(z, z), mul(y, y)), mul(x, x)) < 625.0 {
                        self.step_sound(arena, sound, material, volume)?;
                    }
                }
            }
        }
        let [x, y, z] = world_pos(arena, note.frame)?;
        self.owners.sound_arena.sound_emit(
            SVector::new(x, y, z),
            mul(volume, 10.0),
            0.5,
            1,
            Some(self.owners.actor.owner.identity()),
            self.owners.game.get_game_time() as u32,
        );
        if *self.fields.track_steps != 0 {
            *self.fields.track_steps = self.fields.track_steps.wrapping_sub(1);
            let name = if note.value == human::NOTE_STEP_R {
                b"r_foot"
            } else {
                b"l_foot"
            };
            if child(arena, root, name)?.is_some() {
                return Err("missing footprint CreateTrackEffect owner".into());
            }
        }
        Ok(())
    }

    fn fall(&mut self, arena: &mut ModelArena, value: u32) -> Result<(), String> {
        if self.owners.options.get_game_sounds() < OPTION_HIGH {
            return Ok(());
        }
        let upper = value == human::NOTE_FALL_UPPER;
        let jump = (human::ANIM_JUMPL1..=human::ANIM_JUMPR3).contains(self.fields.anim_id);
        let (id, volume) = if upper {
            (human::SOUND_FALL_UPPER, 0.3)
        } else {
            (human::SOUND_FALL_LOWER, 0.5)
        };
        self.one_shot(arena, id, Some(if jump { volume } else { 1.0 }))?;
        if upper
            && self.fields.runtime.rendered
            && child(arena, self.owners.actor.model.root(), b"back2")?.is_some()
            && self.owners.options.get_particles() >= OPTION_HIGH
        {
            return Err("missing landing CreateParticle owner".into());
        }
        Ok(())
    }

    // mafia-re 2a0d9f5 game/actors/C_human.cpp:9728-9735,9821-9846.
    fn pump(&mut self, arena: &mut ModelArena) -> Result<(), String> {
        let runtime = &mut self.fields.runtime;
        runtime.effect_step = 0;
        let item = self.fields.inventory.right_hand().item_id();
        if i32::from(item) == human::GAMEITEM_SHOTGUN {
            let weapon = runtime
                .weapon_model
                .ok_or("shotgun pump has no weapon model")?;
            runtime.effect_frame = child(arena, weapon.root(), b"foregrip")?;
            if runtime.effect_frame.is_some() {
                runtime.effect_pos = 0.0;
                runtime.effect_speed = 0.01;
                runtime.effect_step = human::WEAPON_EFFECT_PUMP;
            }
        } else if !matches!(
            item,
            human::GAMEITEM_SPRINGFIELD | human::GAMEITEM_MOSIN_NAGANT
        ) {
            return Ok(());
        }
        if let Some(sound) = runtime.pump_sound {
            self.pump_sound(arena, sound)?;
        }
        Ok(())
    }
}
