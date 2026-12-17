//! `C_bridge` runtime helpers, `ShutDown` (`0x56a7b0`), `GameDone` (`0x56a600`),
//! admission, and exact binary math for `GameInit` (`0x569510`), `AI`
//! (`0x567fb0`), and `Update` (`0x568540`).
//!
//! Verified against pinned PC `Game.exe`
//! (`08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27`, base
//! `0x400000`) and corroborated by `mafia-re` (`c894500`,
//! `game/actors/C_bridge.cpp` and `game/actors/C_bridge.h`).

use super::{ActorVtable, ActorWorld, ActorWorldError};
use crate::bridge_actor::{BridgeGlobalState, BridgeState, TrafficBridgeCarRegistry, PARNIKS};
use crate::frame_transform::FrameKey;
use crate::game_collision::GameCollision;
use crate::model_loading::ModelArena;
use crate::native_precision::{add, div, mul, sqrt, sub};
use crate::script_scheduler::ActorReferenceId;

/// Report recorded per `C_bridge::GameInit` run in `ActorsGameInit`.
#[derive(Clone, Debug, PartialEq)]
pub struct BridgeGameInitReport {
    pub actor: ActorReferenceId,
    pub index: usize,
    pub leaf_colls: usize,
    pub other_leaf_colls: usize,
    pub lights_found: usize,
    pub has_nadparnik_coll: bool,
    pub parnik_def_loaded: bool,
    pub warmup_ticks: u32,
}

/// Read-only diagnostic summary of one `C_bridge` actor in a loaded mission.
#[derive(Clone, Debug, PartialEq)]
pub struct BridgeCensusEntry {
    pub name: Vec<u8>,
    pub index: usize,
    pub other_frame_name: Option<Vec<u8>>,
    pub leaf_colls: usize,
    pub other_leaf_colls: usize,
    pub lights_found: usize,
    pub over_found: bool,
}

/// Read-only census of every `C_bridge` actor in a mission.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BridgeCensus {
    pub entries: Vec<BridgeCensusEntry>,
    pub parnik_def_bytes: Option<usize>,
    pub lodriver_predicted: Option<String>,
}

/// Exact inlined `S_vector::Magnitude` used by `C_bridge::GameInit` at
/// `0x569dfa..0x569e6a` (nadparnik bbox radius) and `0x569fd7..0x56a059`
/// (`uzlyDist`):
/// - `sq = (x * x + y * y) + z * z`
/// - `sq.to_bits() as i32 < 0x322bcc77` -> `0.0`
/// - `|sq - 1.0| < f64::from(1.0e-8_f32)` (`0x6232e8`) -> `1.0`
/// - else `sqrt(sq)`
pub fn bridge_vector_magnitude(v: [f32; 3]) -> f32 {
    let [x, y, z] = v;
    let sq = add(add(mul(x, x), mul(y, y)), mul(z, z));
    if (sq.to_bits() as i32) < 0x322b_cc77_i32 {
        return 0.0;
    }
    if f64::from(sub(sq, 1.0).abs()) < f64::from(1.0e-8_f32) {
        return 1.0;
    }
    sqrt(sq)
}

/// Exact `S_vector::Normalize` inlined in `C_bridge::Update` at
/// `0x569305..0x569426`:
/// - `sq = (z * z + y * y) + x * x` (note reverse lane order vs `C_pumper` / `C_actor`)
/// - `|sq - 1.0| < f64::from(1.0e-8_f32)` -> unchanged
/// - `sq < 1.0e-8_f32` (`0x62323c`) -> fallback axis `x != 0`, else `z != 0`, else `y`
/// - else `v * (1.0 / sqrt(sq))`
pub fn bridge_parnik_dir_normalize(mut v: [f32; 3]) -> [f32; 3] {
    let [x, y, z] = v;
    let sq = add(add(mul(z, z), mul(y, y)), mul(x, x));
    if f64::from(sub(sq, 1.0).abs()) < f64::from(1.0e-8_f32) {
        return v;
    }
    // `0x569346..0x569355`: `flds sq; fcomps 1e-8f; fnstsw; testb $5, %ah; jp 0x5693fa`.
    // For NaN, C0=1 & C2=1 -> even parity -> `jp` is taken, so NaN falls
    // through to `fsqrt` (matching `sq < 1e-8f` evaluating false for NaN).
    if sq < f32::from_bits(0x322b_cc77) {
        if x != 0.0 {
            v[0] = if x < 0.0 { -1.0 } else { 1.0 };
        } else if z != 0.0 {
            v[2] = if z < 0.0 { -1.0 } else { 1.0 };
        } else {
            v[1] = if y < 0.0 { -1.0 } else { 1.0 };
        }
        return v;
    }
    let inv = div(1.0, sqrt(sq));
    [mul(x, inv), mul(y, inv), mul(z, inv)]
}

/// Exact cubic Hermite point evaluation in `C_bridge::Update` (`0x568faf..0x569135`
/// and `0x569139..0x5692cf`):
/// `(((p0 * h1) + (p1 * h2)) + ((len * d0) * h3)) + ((len * d1) * h4)`.
pub fn bridge_hermite_point(
    p0: [f32; 3],
    d0: [f32; 3],
    p1: [f32; 3],
    d1: [f32; 3],
    len: f32,
    t: f32,
) -> [f32; 3] {
    let t2 = mul(t, t);
    let t3 = mul(t2, t);
    let two_t3 = add(t3, t3);
    let three_t2 = mul(t2, 3.0);
    let h1 = add(sub(two_t3, three_t2), 1.0);
    let h2 = sub(three_t2, two_t3);
    let h3 = add(sub(t3, add(t2, t2)), t);
    let h4 = sub(t3, t2);
    [0, 1, 2].map(|k| {
        let a = mul(h1, p0[k]);
        let b = mul(h2, p1[k]);
        let c = mul(mul(len, d0[k]), h3);
        let d = mul(mul(len, d1[k]), h4);
        add(add(add(a, b), c), d)
    })
}

/// Sound midpoint `(a + b) * 0.5f` (`Game.exe 0x5699ca..0x569a12` and
/// `0x569ae8..0x569b30`).
pub fn bridge_sound_midpoint(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [0, 1, 2].map(|k| mul(add(a[k], b[k]), 0.5))
}

impl ActorWorld {
    pub fn bridge_mut(
        &mut self,
        actor: ActorReferenceId,
    ) -> Result<&mut BridgeState, ActorWorldError> {
        let i = self.ready(actor)?;
        self.actors[i]
            .bridge
            .as_mut()
            .ok_or(ActorWorldError::NotBridge)
    }

    pub fn bridge_globals(&self) -> &BridgeGlobalState {
        &self.bridge_globals
    }

    pub fn bridge_globals_mut(&mut self) -> &mut BridgeGlobalState {
        &mut self.bridge_globals
    }

    pub fn bridge_traffic_registry(&self) -> &TrafficBridgeCarRegistry {
        &self.bridge_traffic_registry
    }

    pub fn bridge_traffic_registry_mut(&mut self) -> &mut TrafficBridgeCarRegistry {
        &mut self.bridge_traffic_registry
    }

    /// Preflight admission for `C_bridge::GameInit` (`GAME 0x569510`), checked
    /// with zero side effects before the step mutates arena/collision state.
    pub fn bridge_game_init_admission(
        &self,
        arena: &ModelArena,
        actor: ActorReferenceId,
    ) -> Result<(), String> {
        self.base_game_init_admission(arena, actor)?;
        let i = self.index(actor).unwrap();
        if self.actors[i].state.vtable != ActorVtable::Bridge {
            return Err("C_bridge::GameInit: actor is not C_bridge".into());
        }
        let bridge = self.actors[i]
            .bridge
            .as_ref()
            .ok_or("C_bridge::GameInit: missing BridgeState")?;
        if bridge.holds_game_init_state() {
            return Err(
                "C_bridge::GameInit: bridge already holds GameInit state (re-Init refused)".into(),
            );
        }
        let frame_ref = self.actors[i]
            .state
            .frame
            .ok_or("C_bridge::GameInit: bridge actor has no frame")?;
        let frame = FrameKey(frame_ref.identity());
        arena
            .frame(frame)
            .map_err(|error| format!("C_bridge::GameInit frame: {error:?}"))?;
        let links = arena
            .links(frame)
            .map_err(|error| format!("C_bridge::GameInit frame links: {error:?}"))?;
        if let Some(parent) = links.parent {
            arena
                .frame(parent)
                .map_err(|error| format!("C_bridge::GameInit frame parent: {error:?}"))?;
        }
        let other_ref = bridge
            .other_frame
            .ok_or("C_bridge::GameInit: bridge has no resolved other_frame")?;
        let other = FrameKey(other_ref.identity());
        arena
            .frame(other)
            .map_err(|error| format!("C_bridge::GameInit other_frame: {error:?}"))?;
        if bridge.index > 1 {
            return Err(format!(
                "C_bridge::GameInit: bridge index {} outside 0..=1",
                bridge.index
            ));
        }
        Ok(())
    }

    /// GAME `0x56a7b0` (RVA `0x16a7b0`) `C_bridge::ShutDown(bool shut)`:
    /// stores `this->shut = shut` (`+0x13c`) and, when `nadparnik_coll`
    /// (`+0xb4`) is present, removes it from `gifCollision` via `DynErase`.
    pub fn bridge_shut_down(
        &mut self,
        collision: &mut GameCollision,
        actor: ActorReferenceId,
        shut: bool,
    ) -> Result<(), String> {
        let bridge = self
            .bridge_mut(actor)
            .map_err(|error| format!("C_bridge::ShutDown: {error:?}"))?;
        bridge.set_shutdown_byte(u8::from(shut));
        if let Some(coll) = bridge.nadparnik_coll.as_mut() {
            collision
                .dyn_erase(coll)
                .map_err(|error| format!("C_bridge::ShutDown DynErase: {error:?}"))?;
            bridge.nadparnik_inserted = false;
        }
        Ok(())
    }

    /// GAME `0x56a600` (RVA `0x16a600`) `C_bridge::GameDone`:
    /// 1. If `nadparnik_coll`: `gifCollision.DynErase(nadparnik_coll)` and delete it;
    /// 2. `C_actor::GameDone()` (`0x4063e0`);
    /// 3. Release `sound` and `signal_sound` (clearing pointers to NULL);
    /// 4. If `index != 0`: for each steamship `0..PARNIKS`, release `model`,
    ///    `leonardo`, and `kate` (note: native `GameDone` omits
    ///    `parnik[i].sound->Release()`; see [`Self::release_bridge_game_init_for_disposal`]
    ///    for host zero-leak cleanup);
    /// 5. Set `globalFirstBridge = true`.
    pub fn bridge_game_done(
        &mut self,
        arena: &mut ModelArena,
        collision: &mut GameCollision,
        actor: ActorReferenceId,
    ) -> Result<(), String> {
        let i = self
            .ready(actor)
            .map_err(|error| format!("C_bridge::GameDone actor: {error:?}"))?;
        if self.actors[i].state.vtable != ActorVtable::Bridge || self.actors[i].bridge.is_none() {
            return Err("C_bridge::GameDone: actor is not C_bridge".into());
        }
        let nadparnik = self.actors[i]
            .bridge
            .as_mut()
            .unwrap()
            .nadparnik_coll
            .take();
        if let Some(mut coll) = nadparnik {
            collision
                .dyn_erase(&mut coll)
                .map_err(|error| format!("C_bridge::GameDone DynErase: {error:?}"))?;
            self.actors[i].bridge.as_mut().unwrap().nadparnik_inserted = false;
        }
        self.base_game_done(arena, actor)?;
        let (sound, signal_sound, index) = {
            let b = self.actors[i].bridge.as_mut().unwrap();
            let s = b.sound.take();
            let ss = b.signal_sound.take();
            b.colls.clear();
            b.other_colls.clear();
            b.lights = [None; 6];
            b.game_init_entered = false;
            (s, ss, b.index)
        };
        if let Some(sound) = sound {
            arena
                .release(sound.frame())
                .map_err(|error| format!("C_bridge::GameDone sound->Release: {error:?}"))?;
        }
        if let Some(signal_sound) = signal_sound {
            arena
                .release(signal_sound.frame())
                .map_err(|error| format!("C_bridge::GameDone signal_sound->Release: {error:?}"))?;
        }
        if index != 0 {
            for slot in 0..PARNIKS {
                let model = self.bridge_globals.parnik[slot].model.take();
                let leonardo = self.bridge_globals.parnik[slot].leonardo.take();
                let kate = self.bridge_globals.parnik[slot].kate.take();
                if let Some(m) = model {
                    arena.release(m).map_err(|error| {
                        format!("C_bridge::GameDone parnik[{slot}].model->Release: {error:?}")
                    })?;
                }
                if let Some(l) = leonardo {
                    arena.release(l).map_err(|error| {
                        format!("C_bridge::GameDone parnik[{slot}].leonardo->Release: {error:?}")
                    })?;
                }
                if let Some(k) = kate {
                    arena.release(k).map_err(|error| {
                        format!("C_bridge::GameDone parnik[{slot}].kate->Release: {error:?}")
                    })?;
                }
            }
        }
        self.bridge_globals.global_first_bridge = true;
        Ok(())
    }

    /// Host terminal disposal for a bridge that entered `C_bridge::GameInit`.
    /// Runs native [`Self::bridge_game_done`] (`0x56a600`) and then, for
    /// `index != 0`, additionally releases `parnik[i].sound` (which native
    /// `C_bridge::GameDone` at `0x56a66c..0x56a69b` omits, leaking one caller
    /// reference per steamship sound). Explicitly host cleanup, not native
    /// `GameDone` behavior.
    pub fn release_bridge_game_init_for_disposal(
        &mut self,
        arena: &mut ModelArena,
        collision: &mut GameCollision,
        actor: ActorReferenceId,
    ) -> Result<(), String> {
        let index = self
            .bridge(actor)
            .map_err(|error| format!("BridgeRelease: {error:?}"))?
            .index;
        self.bridge_game_done(arena, collision, actor)?;
        if index != 0 {
            for slot in 0..PARNIKS {
                if let Some(sound) = self.bridge_globals.parnik[slot].sound.take() {
                    arena.release(sound.frame()).map_err(|error| {
                        format!("BridgeRelease parnik[{slot}].sound->Release: {error:?}")
                    })?;
                }
            }
        }
        Ok(())
    }

    /// Host terminal cleanup of any remaining live steamship frames/sounds in
    /// `bridge_globals.parnik[0..2]` (including `parnik[i].sound` left live
    /// after a native [`Self::bridge_game_done`] call, since `Game.exe`
    /// `0x56a66c..0x56a69b` omits `parnik[i].sound->Release()`). Explicitly
    /// host cleanup, not native `GameDone` behavior.
    pub fn release_bridge_steamships_for_disposal(
        &mut self,
        arena: &mut ModelArena,
    ) -> Result<(), String> {
        if !self.bridge_globals.holds_live_steamships() {
            return Ok(());
        }
        for slot in 0..PARNIKS {
            let ship = &mut self.bridge_globals.parnik[slot];
            let model = ship.model.take();
            let leonardo = ship.leonardo.take();
            let kate = ship.kate.take();
            let sound = ship.sound.take();
            if let Some(m) = model {
                arena.release(m).map_err(|error| {
                    format!("BridgeRelease parnik[{slot}].model->Release: {error:?}")
                })?;
            }
            if let Some(l) = leonardo {
                arena.release(l).map_err(|error| {
                    format!("BridgeRelease parnik[{slot}].leonardo->Release: {error:?}")
                })?;
            }
            if let Some(k) = kate {
                arena.release(k).map_err(|error| {
                    format!("BridgeRelease parnik[{slot}].kate->Release: {error:?}")
                })?;
            }
            if let Some(s) = sound {
                arena.release(s.frame()).map_err(|error| {
                    format!("BridgeRelease parnik[{slot}].sound->Release: {error:?}")
                })?;
            }
        }
        Ok(())
    }

    /// All live `C_bridge` actors holding `GameInit` state that need host
    /// disposal before `Scene::Release`.
    pub fn bridges_holding_game_init_state(&self) -> Vec<ActorReferenceId> {
        self.actors
            .iter()
            .filter_map(|slot| {
                let bridge = slot.bridge.as_ref()?;
                (slot.state.vtable == ActorVtable::Bridge && bridge.holds_game_init_state())
                    .then_some(slot.lifetime.reference())
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bridge_actor::{
        TrafficBridgeEntry, TrafficCarPathSnapshot, PARNIK_NODES, PARNIK_ROUTES,
    };

    #[test]
    fn bridge_vector_magnitude_matches_native_thresholds_and_lane_order() {
        assert_eq!(bridge_vector_magnitude([0.0, 0.0, 0.0]), 0.0);
        // Below 0x322bcc77 (~1e-8) returns 0.0.
        assert_eq!(bridge_vector_magnitude([1.0e-5, 0.0, 0.0]), 0.0);
        // Within f64::from(1e-8_f32) of 1.0 returns exact 1.0.
        assert_eq!(bridge_vector_magnitude([1.0, 0.0, 0.0]), 1.0);
        assert_eq!(
            bridge_vector_magnitude([1.0 + 1.0e-9, 0.0, 0.0]).to_bits(),
            1.0_f32.to_bits()
        );
        // Asymmetric lanes verify (x*x + y*y) + z*z order.
        let v = [16777216.0_f32, 1.0_f32, 3.0_f32];
        let expected = sqrt(add(add(mul(v[0], v[0]), mul(v[1], v[1])), mul(v[2], v[2])));
        assert_eq!(bridge_vector_magnitude(v).to_bits(), expected.to_bits());
    }

    #[test]
    fn bridge_parnik_dir_normalize_matches_reverse_lane_order_and_fallbacks() {
        // Fallback when sq < 1e-8_f32: x != 0 -> +-1 on x, else z != 0 -> +-1 on z, else y -> +-1 on y.
        assert_eq!(
            bridge_parnik_dir_normalize([-1.0e-6, 0.0, 0.0]),
            [-1.0, 0.0, 0.0]
        );
        assert_eq!(
            bridge_parnik_dir_normalize([0.0, 0.0, 1.0e-6]),
            [0.0, 0.0, 1.0]
        );
        assert_eq!(
            bridge_parnik_dir_normalize([0.0, -1.0e-6, 0.0]),
            [0.0, -1.0, 0.0]
        );
        assert_eq!(
            bridge_parnik_dir_normalize([0.0, 0.0, 0.0]),
            [0.0, 1.0, 0.0]
        );
        // Unit vector stays untouched.
        assert_eq!(
            bridge_parnik_dir_normalize([0.0, 0.0, -1.0]),
            [0.0, 0.0, -1.0]
        );
        // Non-unit vector normalizes with (z*z + y*y) + x*x.
        let v = [3.0_f32, 4.0_f32, 12.0_f32];
        let norm = bridge_parnik_dir_normalize(v);
        assert!((norm[0] - 3.0 / 13.0).abs() < 1e-6);
        assert!((norm[1] - 4.0 / 13.0).abs() < 1e-6);
        assert!((norm[2] - 12.0 / 13.0).abs() < 1e-6);
        // NaN falls through to fsqrt (matching x87 `jp 0x5693fa` when C0=1,C2=1).
        let nan_norm = bridge_parnik_dir_normalize([f32::NAN, 1.0, 0.0]);
        assert!(nan_norm.iter().all(|c| c.is_nan()));
    }

    #[test]
    fn bridge_hermite_point_matches_endpoints_and_midpoint() {
        let p0 = [0.0, 2.0, 4.0];
        let p1 = [10.0, 2.0, 14.0];
        let d0 = [1.0, 0.0, 0.0];
        let d1 = [0.0, 0.0, 1.0];
        assert_eq!(bridge_hermite_point(p0, d0, p1, d1, 15.0, 0.0), p0);
        assert_eq!(bridge_hermite_point(p0, d0, p1, d1, 15.0, 1.0), p1);
        let mid = bridge_hermite_point(p0, d0, p1, d1, 16.0, 0.5);
        // At t=0.5: h1=0.5, h2=0.5, h3=0.125, h4=-0.125
        // x = 0*0.5 + 10*0.5 + 16*1*0.125 + 0 = 7.0
        // y = 2*0.5 + 2*0.5 = 2.0
        // z = 4*0.5 + 14*0.5 + 0 + 16*1*(-0.125) = 7.0
        assert_eq!(mid, [7.0, 2.0, 7.0]);
    }

    #[test]
    fn parnik_def_load_and_missing_fallback() {
        let mut globals = BridgeGlobalState::default();
        assert_eq!(globals.load_parnik_def(None), Ok(false));
        for r in 0..PARNIK_ROUTES {
            for n in 0..PARNIK_NODES {
                assert_eq!(globals.uzly[r][n].pos, [0.0, 0.0, 0.0]);
                assert_eq!(globals.uzly[r][n].dir, [1.0, 0.0, 0.0]);
            }
        }
        assert!(globals.load_parnik_def(Some(&[0u8; 8])).is_err());

        let mut raw = vec![0u8; 8 + PARNIK_ROUTES * PARNIK_NODES * 24];
        raw[0..4].copy_from_slice(&4u32.to_le_bytes());
        raw[4..8].copy_from_slice(&7u32.to_le_bytes());
        // Write route 2, node 3 pos=[1,2,3], dir=[0,0,1]
        let off = 8 + (2 * PARNIK_NODES + 3) * 24;
        for (idx, val) in [1.0_f32, 2.0, 3.0, 0.0, 0.0, 1.0].into_iter().enumerate() {
            raw[off + idx * 4..off + idx * 4 + 4].copy_from_slice(&val.to_le_bytes());
        }
        assert_eq!(globals.load_parnik_def(Some(&raw)), Ok(true));
        assert_eq!(globals.uzly[2][3].pos, [1.0, 2.0, 3.0]);
        assert_eq!(globals.uzly[2][3].dir, [0.0, 0.0, 1.0]);
    }

    #[test]
    fn traffic_bridge_car_count_matches_reverse_scan_and_prev_next_nodes() {
        let b0 = ActorReferenceId::from_existing(1);
        let b1 = ActorReferenceId::from_existing(2);
        let mut reg = TrafficBridgeCarRegistry::default();
        assert_eq!(reg.get_bridge_car_count(b0), 0);

        // Duplicate entry for b0: reverse scan picks the LAST entry (node 42, not 99).
        reg.bridges.push(TrafficBridgeEntry {
            bridge: b0,
            node: 99,
        });
        reg.bridges.push(TrafficBridgeEntry {
            bridge: b0,
            node: 42,
        });
        reg.active_cars.push(TrafficCarPathSnapshot {
            next_node: 0,
            path_road_nodes: vec![42, 10], // matches path[next]
        });
        reg.active_cars.push(TrafficCarPathSnapshot {
            next_node: 1,
            path_road_nodes: vec![42, 10], // matches path[next - 1]
        });
        reg.active_cars.push(TrafficCarPathSnapshot {
            next_node: 0,
            path_road_nodes: vec![99, 42], // next==0 so prev not checked; node 99 ignored
        });
        reg.active_cars.push(TrafficCarPathSnapshot {
            next_node: 1,
            path_road_nodes: vec![42, 42], // both match -> still counts once!
        });
        assert_eq!(reg.get_bridge_car_count(b0), 3);
        assert_eq!(reg.get_bridge_car_count(b1), 0);
    }
}
