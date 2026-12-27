//! Borrow the selected scene only when USE_LIGHTCACHE is reached. The
//! retained cache owns the light identities, never a copy of the scene.
#![forbid(unsafe_code)]

use super::{
    scene_key, FrameKey, FrameReferenceId, GameInlineState, ModelArena, SceneKey,
    ScriptPresentationWorld,
};
use crate::actor_frames::FrameUserData;
use crate::frame_transform::FrameKind;
use crate::mission_effects::{
    collect_scene_lights, LightCacheBackend, LightCacheHeader, LightFrameId, LightFrameView,
    LightTraversalBackend, SceneId, SessionLightCache,
};
use crate::model_loading::ModelError;

pub(in crate::mission_load_session) fn use_light_cache(
    world: ScriptPresentationWorld<'_>,
    game: &mut GameInlineState,
) -> Result<(), String> {
    game.set_light_cache_time(-1);
    let cache = game.light_cache.get_or_insert_with(|| SessionLightCache {
        header: LightCacheHeader {
            begin_token: 0,
            end_token: 0,
            field_178: u32::MAX,
        },
        lights: Vec::new(),
    });
    // Reset and append in place so a failed traversal keeps its reached prefix.
    cache.lights.clear();
    cache.header.use_lightcache(&mut SceneLights {
        arena: world.arena,
        scene: world.scene,
        collected: &mut cache.lights,
    })
}

struct SceneLights<'a> {
    arena: &'a ModelArena,
    scene: FrameReferenceId,
    collected: &'a mut Vec<LightFrameId>,
}

impl LightCacheBackend for SceneLights<'_> {
    type Error = String;

    fn active_scene(&self) -> Result<SceneId, String> {
        Ok(SceneId(scene_key(self.arena, self.scene)?.root().0))
    }

    fn collect(&mut self, _: &mut LightCacheHeader, scene: SceneId) -> Result<(), String> {
        // The scene's sector ring can be empty or start at another sector.
        // Its primary sector is the root of the frame hierarchy.
        let primary = self
            .arena
            .scene_primary_sector(SceneKey(FrameKey(scene.0)))
            .map_err(|error| format!("USE_LIGHTCACHE primary sector: {error:?}"))?;
        // Each live frame can occur at most once in a valid subtree.
        let mut remaining = self.arena.frames.len();
        collect_scene_lights(self, LightFrameId(primary.frame().0), &mut remaining)
            .map_err(|error| format!("USE_LIGHTCACHE traversal: {error:?}"))
    }
}

impl LightTraversalBackend for SceneLights<'_> {
    type Error = ModelError;

    fn frame(&self, id: LightFrameId) -> Result<LightFrameView, ModelError> {
        let key = FrameKey(id.0);
        let links = self.arena.links(key)?;
        let user_data_word = match self.arena.user_data(key)? {
            // Only the null/non-null test of the record's first word is needed.
            FrameUserData::ActorRecord(record) => {
                Some(u32::from(self.arena.actor_data_record(record)?.is_some()))
            }
            _ => self.arena.frame_user_data_word(key)?,
        };
        let mut view = LightFrameView {
            user_data_word,
            first_child: links.child.map(|child| LightFrameId(child.0)),
            next_sibling: links.next.map(|next| LightFrameId(next.0)),
            ..LightFrameView::default()
        };
        if user_data_word.unwrap_or(0) == 0 && self.arena.state(key)?.kind == FrameKind::Light {
            view.frame_type = 2;
            view.light_kind = self.arena.light_type_of(key)? as i32;
        }
        Ok(view)
    }

    fn append(&mut self, id: LightFrameId) -> Result<(), ModelError> {
        self.collected.push(id);
        Ok(())
    }
}
