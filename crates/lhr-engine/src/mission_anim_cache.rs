//! Original `C_I3D_cache<I3D_animation_set>::Create` (Game RVA 0x104f0,
//! VA 0x4104f0; SHA-256
//! 08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27) over
//! the `anim_cache` global (GAME 0x647d80), the Animation slot of the same
//! [`MissionCaches`] owner that startup, `C_mission::UnInit` and terminal
//! disposal use. `C_game::Init` inlines this body twice, both before the
//! ShadowModels gate (GAME 0x5a0fee-0x5a12cd; the second copy, for
//! `FormuleVolant`, starts its search at 0x5a1094 and keeps its miss path
//! out of line at 0x5a1593); both copies and the out-of-line one read the
//! same steps (REA ev_87277de289749d693f22d694e0d2edf04757663ab8030f4e1ee2a0061868f908
//! for 0x4104f0, ev_3a6fb96e40166ef2ba3140edecbbe9ce3ffdcd221e7d448a532b9ff13116bba7
//! for the Init copies; mafia-re c894500 game/I3D_cache.h:285-340).
use super::model_cache::matches_name;
use super::*;
use crate::animation_set_keys::AnimationSetOwner;
use crate::animation_set_store::AnimationSetKey;

const I3DERR_NOFILE: i32 = 0x8000_0001u32 as i32;
const I3DERR_OUTOFMEM: i32 = 0x8000_0002u32 as i32;
const I3DERR_FILECORRUPTED: i32 = 0x8000_000au32 as i32;
const ANIM_SLOT: usize = 2;

/// `Create`'s return and its `*obj`: the set carries one reference for the
/// caller, which the caller releases.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AnimCacheCreate {
    pub result: i32,
    pub set: Option<AnimationSetKey>,
}

/// `I3D_animation_set::Open(path, 0, ...)` over one cache item's set: the
/// HRESULT, or a host fault that is not an original result.
pub type AnimationSetOpen<'a> =
    dyn FnMut(&mut AnimationSetOwner, &[u8]) -> Result<i32, String> + 'a;

#[derive(Debug)]
pub enum AnimCacheCreateError<E> {
    Cache(MissionCacheError<E>),
    Unsupported {
        entry: u32,
        detail: &'static str,
    },
    /// A host fault of the set's `Open` (no HRESULT stands in for it). The
    /// new set is released and the cache interrupted.
    Open {
        path: Vec<u8>,
        detail: String,
    },
}

impl<E> From<MissionCacheError<E>> for AnimCacheCreateError<E> {
    fn from(error: MissionCacheError<E>) -> Self {
        Self::Cache(error)
    }
}

impl MissionCaches {
    /// `anim_cache.Create(name, &set, NULL, NULL)`: the cached set of a
    /// matching name gets a reference (`AddRef`); otherwise a new set from
    /// `CreateNew` (`I3D_driver::CreateAnimationSet`) is opened through each
    /// directory in order with flags 0. `I3DERR_NOFILE` and other negative
    /// results try the next directory; `I3DERR_OUTOFMEM` and
    /// `I3DERR_FILECORRUPTED` release the set and return. A success first
    /// evicts the first item nobody else holds (reference count 1) when the
    /// items reach `cache_size`, then appends the set with the name and
    /// gives the caller a reference. Without any success the set is released
    /// and `*obj` stays NULL with the last result (NOFILE for no directory).
    ///
    /// `open` is the set's `I3D_animation_set::Open(path, 0, ...)`. Entered
    /// host errors interrupt this cache, as the model cache's do; rejected
    /// admission leaves it usable.
    pub fn create_animation_set<B: MissionCacheAllocator>(
        &mut self,
        arena: &mut ModelArena,
        name: &[u8],
        backend: &mut B,
        open: &mut AnimationSetOpen<'_>,
    ) -> Result<AnimCacheCreate, AnimCacheCreateError<B::Error>> {
        self.bind(arena, backend)?;
        if self.caches[ANIM_SLOT].destructed {
            return Err(MissionCacheError::Destructed.into());
        }
        if self.caches[ANIM_SLOT].interrupted {
            return Err(MissionCacheError::Interrupted.into());
        }
        let name = &name[..name.iter().position(|&x| x == 0).unwrap_or(name.len())];
        if !name.is_ascii() {
            // The out-of-line Create's comparison site; Init's inlined
            // copies stop at the same comparison.
            return Err(AnimCacheCreateError::Unsupported {
                entry: 0x4105c7,
                detail: "cache comparison requires original non-ASCII CRT locale",
            });
        }
        let result = self.create_animation_set_entered(arena, name, backend, open);
        if result.is_err() {
            self.caches[ANIM_SLOT].interrupted = true;
        }
        result
    }

    fn create_animation_set_entered<B: MissionCacheAllocator>(
        &mut self,
        arena: &mut ModelArena,
        name: &[u8],
        backend: &mut B,
        open: &mut AnimationSetOpen<'_>,
    ) -> Result<AnimCacheCreate, AnimCacheCreateError<B::Error>> {
        for index in 0..self.caches[ANIM_SLOT].items.len() {
            if !self.anim_item_matches(index, name, backend)? {
                continue;
            }
            let set = self.anim_item_set(index)?;
            arena
                .animation_sets_mut()
                .add_ref(set)
                .map_err(MissionCacheError::AnimationSet)?;
            return Ok(AnimCacheCreate {
                result: 0,
                set: Some(set),
            });
        }
        let set = arena.animation_sets_mut().create();
        let mut adopted = false;
        let created = self.create_new_animation_set(arena, set, &mut adopted, name, backend, open);
        if created.is_err() && !adopted {
            // Every error after CreateNew (an Open fault, a temporary or name
            // string, the item push) drops the new set's only reference,
            // unless a pushed item already holds it.
            let _ = arena.animation_sets_mut().release(set);
        }
        created
    }

    /// `Create`'s miss arm after `CreateNew`: the directory search over the
    /// new set. `adopted` turns true once a pushed item holds the set.
    fn create_new_animation_set<B: MissionCacheAllocator>(
        &mut self,
        arena: &mut ModelArena,
        set: AnimationSetKey,
        adopted: &mut bool,
        name: &[u8],
        backend: &mut B,
        open: &mut AnimationSetOpen<'_>,
    ) -> Result<AnimCacheCreate, AnimCacheCreateError<B::Error>> {
        let mut result = I3DERR_NOFILE;
        for directory in 0..self.caches[ANIM_SLOT].dirs.len() {
            let (temporary, path) = self.anim_directory_path(directory, name, backend)?;
            let opened = arena
                .animation_sets_mut()
                .get_mut(set)
                .map_err(MissionCacheError::AnimationSet)
                .map_err(AnimCacheCreateError::from)
                .and_then(|owner| {
                    open(owner, &path).map_err(|detail| AnimCacheCreateError::Open {
                        path: path.clone(),
                        detail,
                    })
                });
            result = opened?;
            self.strings
                .destruct_string(temporary, backend)
                .map_err(MissionCacheError::Strings)?;
            self.caches[ANIM_SLOT]
                .pending_names
                .retain(|&key| key != temporary);
            if result == I3DERR_NOFILE {
                continue;
            }
            if result == I3DERR_OUTOFMEM || result == I3DERR_FILECORRUPTED {
                arena
                    .animation_sets_mut()
                    .release(set)
                    .map_err(MissionCacheError::AnimationSet)?;
                return Ok(AnimCacheCreate { result, set: None });
            }
            if result < 0 {
                continue;
            }
            let limit = self.header_word(ANIM_SLOT, 0x24);
            if self.caches[ANIM_SLOT].items.len() as u64 >= u64::from(limit) {
                for m in 0..self.caches[ANIM_SLOT].items.len() {
                    let held = self.anim_item_set(m)?;
                    let count = arena
                        .animation_sets()
                        .ref_count(held)
                        .map_err(MissionCacheError::AnimationSet)?;
                    if count == 1 {
                        arena
                            .animation_sets_mut()
                            .release(held)
                            .map_err(MissionCacheError::AnimationSet)?;
                        self.erase_item(ANIM_SLOT, m, backend)?;
                        break;
                    }
                }
            }
            let key = self.push_null_item(ANIM_SLOT, backend)?;
            self.caches[ANIM_SLOT].items.last_mut().unwrap().resource =
                Some(CacheResource::Animation(set));
            *adopted = true;
            self.strings
                .assign(key, Some(name), backend)
                .map_err(MissionCacheError::Strings)?;
            arena
                .animation_sets_mut()
                .add_ref(set)
                .map_err(MissionCacheError::AnimationSet)?;
            return Ok(AnimCacheCreate {
                result,
                set: Some(set),
            });
        }
        arena
            .animation_sets_mut()
            .release(set)
            .map_err(MissionCacheError::AnimationSet)?;
        Ok(AnimCacheCreate { result, set: None })
    }

    fn anim_item_set<E>(&self, index: usize) -> Result<AnimationSetKey, MissionCacheError<E>> {
        match self.caches[ANIM_SLOT].items[index].resource {
            Some(CacheResource::Animation(set)) => Ok(set),
            _ => Err(MissionCacheError::Interrupted),
        }
    }

    fn rep_bytes<E>(&self, key: CStrKey) -> Result<Option<Vec<u8>>, MissionCacheError<E>> {
        let rep = self
            .strings
            .string(key)
            .map_err(|e| MissionCacheError::Strings(e.into()))?
            .rep;
        rep.map(|rep| self.strings.rep(rep).map(|rep| rep.bytes.clone()))
            .transpose()
            .map_err(|e| MissionCacheError::Strings(e.into()))
    }

    /// `items[i].name.Match(name)` with the request's `C_str` temporary
    /// constructed and destroyed around each comparison (GAME 0x410565 /
    /// 0x403320 in the Init copies), compared by [`c_str_match`].
    fn anim_item_matches<B: MissionCacheAllocator>(
        &mut self,
        index: usize,
        name: &[u8],
        backend: &mut B,
    ) -> Result<bool, AnimCacheCreateError<B::Error>> {
        let temporary = self
            .strings
            .create_null()
            .map_err(|e| MissionCacheError::Strings(e.into()))?;
        self.caches[ANIM_SLOT].pending_names.push(temporary);
        self.strings
            .assign(temporary, Some(name), backend)
            .map_err(MissionCacheError::Strings)?;
        let item = self.rep_bytes(self.caches[ANIM_SLOT].items[index].name)?;
        let request = self.rep_bytes(temporary)?;
        if item.as_ref().is_some_and(|bytes| !bytes.is_ascii()) {
            // As above: the out-of-line Create's site for Init's copies.
            return Err(AnimCacheCreateError::Unsupported {
                entry: 0x4105ef,
                detail: "cached name requires original non-ASCII CRT locale",
            });
        }
        let hit = c_str_match(item.as_deref(), request.as_deref());
        self.strings
            .destruct_string(temporary, backend)
            .map_err(MissionCacheError::Strings)?;
        self.caches[ANIM_SLOT]
            .pending_names
            .retain(|&key| key != temporary);
        Ok(hit)
    }

    /// `dirs[k] + name`, the `C_str` temporary `Open` receives (0x403450).
    fn anim_directory_path<B: MissionCacheAllocator>(
        &mut self,
        directory: usize,
        name: &[u8],
        backend: &mut B,
    ) -> Result<(CStrKey, Vec<u8>), AnimCacheCreateError<B::Error>> {
        let mut path = self
            .rep_bytes(self.caches[ANIM_SLOT].dirs[directory])?
            .unwrap_or_default();
        path.extend_from_slice(name);
        let temporary = self
            .strings
            .create_null()
            .map_err(|e| MissionCacheError::Strings(e.into()))?;
        self.caches[ANIM_SLOT].pending_names.push(temporary);
        self.strings
            .assign(temporary, Some(&path), backend)
            .map_err(MissionCacheError::Strings)?;
        Ok((temporary, path))
    }
}

/// `C_str::Match` (GAME 0x4035d0, mafia-re c894500 common/C_str.h:216-237):
/// with either size 0 (a NULL rep or an empty string) the result is
/// `l1 == l2`, so NULL and empty match each other; otherwise `mask` is
/// matched against `value` with `*`, `?` and ASCII case folding.
fn c_str_match(value: Option<&[u8]>, mask: Option<&[u8]>) -> bool {
    let value = value.unwrap_or_default();
    let mask = mask.unwrap_or_default();
    if value.is_empty() || mask.is_empty() {
        return value.len() == mask.len();
    }
    matches_name(value, mask)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::animation_set_keys::AnimationSetData;

    #[test]
    fn c_str_match_treats_null_and_empty_as_size_zero() {
        assert!(c_str_match(None, None));
        assert!(c_str_match(Some(b""), None));
        assert!(c_str_match(None, Some(b"")));
        assert!(!c_str_match(None, Some(b"a")));
        assert!(!c_str_match(Some(b"a"), Some(b"")));
        assert!(c_str_match(Some(b"Anims\\X.i3d"), Some(b"anims\\x.I3D")));
        assert!(c_str_match(Some(b"abc"), Some(b"a*")));
        assert!(!c_str_match(Some(b"abc"), Some(b"a?")));
    }

    fn loaded(owner: &mut AnimationSetOwner, end_time: u16) -> Result<i32, String> {
        owner.data = Some(AnimationSetData {
            num_anims: 0,
            end_time,
            anims: Vec::new(),
        });
        Ok(0)
    }

    fn cache_with_dirs(dirs: &[&[u8]], memory: &mut CpuMissionCacheMemory) -> MissionCaches {
        let mut cache = MissionCaches::empty().unwrap();
        for dir in dirs {
            cache
                .add_dir(MissionCacheKind::Animation, dir, memory)
                .unwrap();
        }
        cache
    }

    fn create(
        cache: &mut MissionCaches,
        arena: &mut ModelArena,
        memory: &mut CpuMissionCacheMemory,
        name: &[u8],
        open: &mut AnimationSetOpen<'_>,
    ) -> AnimCacheCreate {
        cache
            .create_animation_set(arena, name, memory, open)
            .unwrap()
    }

    #[test]
    fn miss_opens_through_directories_in_order_and_hit_adds_a_reference() {
        let mut memory = CpuMissionCacheMemory::default();
        let mut arena = ModelArena::default();
        let mut cache = cache_with_dirs(&[b"First", b"Anims"], &mut memory);
        let mut paths = Vec::new();
        let mut open = |owner: &mut AnimationSetOwner, path: &[u8]| {
            paths.push(path.to_vec());
            if path.starts_with(b"First") {
                return Ok(I3DERR_NOFILE);
            }
            loaded(owner, 29)
        };
        let first = create(&mut cache, &mut arena, &mut memory, b"Wheel.I3D", &mut open);
        assert_eq!(first.result, 0);
        let set = first.set.unwrap();
        assert_eq!(
            paths,
            vec![b"First\\Wheel.I3D".to_vec(), b"Anims\\Wheel.I3D".to_vec()]
        );
        // The cache's reference and the caller's.
        assert_eq!(arena.animation_sets().ref_count(set), Ok(2));
        assert_eq!(arena.animation_sets().get(set).unwrap().end_time_ms(), 1160);
        assert_eq!(arena.animation_sets_mut().release(set), Ok(1));
        // A case-insensitive hit opens nothing and adds a reference.
        let hit = create(
            &mut cache,
            &mut arena,
            &mut memory,
            b"wheel.i3d",
            &mut |_, _| panic!("a hit opens nothing"),
        );
        assert_eq!(
            hit,
            AnimCacheCreate {
                result: 0,
                set: Some(set)
            }
        );
        assert_eq!(arena.animation_sets().ref_count(set), Ok(2));
        arena.animation_sets_mut().release(set).unwrap();
        assert_eq!(cache.len(MissionCacheKind::Animation), 1);
        // The cache keeps its item until Clear releases it.
        cache
            .clear(MissionCacheKind::Animation, &mut arena, &mut memory)
            .unwrap();
        assert_eq!(arena.animation_sets().live_count(), 0);
        cache
            .destruct(MissionCacheKind::Animation, &mut arena, &mut memory)
            .unwrap();
        assert_eq!(memory.live_allocations(), 0);
    }

    #[test]
    fn failures_release_the_new_set_and_keep_null() {
        let mut memory = CpuMissionCacheMemory::default();
        let mut arena = ModelArena::default();
        let mut cache = cache_with_dirs(&[b"A", b"B"], &mut memory);
        // Every directory misses: the last result, no set.
        let missing = create(
            &mut cache,
            &mut arena,
            &mut memory,
            b"x.i3d",
            &mut |_, _| Ok(I3DERR_NOFILE),
        );
        assert_eq!(
            missing,
            AnimCacheCreate {
                result: I3DERR_NOFILE,
                set: None
            }
        );
        // Other negative results continue to the next directory.
        let mut calls = 0;
        let generic = create(
            &mut cache,
            &mut arena,
            &mut memory,
            b"x.i3d",
            &mut |_, _| {
                calls += 1;
                Ok(0x8000_0005u32 as i32)
            },
        );
        assert_eq!(
            (generic.result, generic.set, calls),
            (0x8000_0005u32 as i32, None, 2)
        );
        // Out of memory and a corrupted file end the search at once.
        for code in [I3DERR_OUTOFMEM, I3DERR_FILECORRUPTED] {
            let mut calls = 0;
            let stop = create(
                &mut cache,
                &mut arena,
                &mut memory,
                b"x.i3d",
                &mut |_, _| {
                    calls += 1;
                    Ok(code)
                },
            );
            assert_eq!((stop.result, stop.set, calls), (code, None, 1));
        }
        assert_eq!(arena.animation_sets().live_count(), 0);
        assert_eq!(cache.len(MissionCacheKind::Animation), 0);
        // No directory: NOFILE without an Open.
        let mut bare = MissionCaches::empty().unwrap();
        let none = create(&mut bare, &mut arena, &mut memory, b"x.i3d", &mut |_, _| {
            panic!("no directory to open through")
        });
        assert_eq!(
            none,
            AnimCacheCreate {
                result: I3DERR_NOFILE,
                set: None
            }
        );
        assert_eq!(arena.animation_sets().live_count(), 0);
        // A host fault interrupts the cache and releases the set.
        let error = cache
            .create_animation_set(&mut arena, b"x.i3d", &mut memory, &mut |_, _| {
                Err("archive unreadable".into())
            })
            .unwrap_err();
        assert!(matches!(error, AnimCacheCreateError::Open { .. }));
        assert_eq!(arena.animation_sets().live_count(), 0);
        assert!(cache.is_interrupted(MissionCacheKind::Animation));
    }

    /// Cache arrays refused by the host allocator once `.1` is set.
    struct RefusedArrays(CpuMissionCacheMemory, bool);
    impl MissionMemoryDomain for RefusedArrays {
        fn mission_memory_domain(&self) -> MissionMemoryDomainId {
            self.0.mission_memory_domain()
        }
    }
    impl crate::c_str::CStrBackend for RefusedArrays {
        type Error = CacheMemoryError;
        fn allocate_string(
            &mut self,
            bytes: u32,
        ) -> Result<Option<crate::c_str::StringAllocation>, Self::Error> {
            self.0.allocate_string(bytes)
        }
        fn free_string(&mut self, id: crate::c_str::StringAllocation) -> Result<(), Self::Error> {
            self.0.free_string(id)
        }
    }
    impl MissionCacheAllocator for RefusedArrays {
        fn allocate_cache_array(&mut self, bytes: u32) -> Result<Option<u32>, Self::Error> {
            if self.1 {
                return Ok(None);
            }
            self.0.allocate_cache_array(bytes)
        }
        fn free_cache_array(&mut self, id: u32) -> Result<(), Self::Error> {
            self.0.free_cache_array(id)
        }
    }

    #[test]
    fn an_item_push_error_after_open_releases_the_new_set() {
        let mut memory = RefusedArrays(CpuMissionCacheMemory::default(), false);
        let mut arena = ModelArena::default();
        let mut cache = MissionCaches::empty().unwrap();
        cache
            .add_dir(MissionCacheKind::Animation, b"A", &mut memory)
            .unwrap();
        // The item array's growth after the successful Open is refused.
        memory.1 = true;
        let error = cache
            .create_animation_set(&mut arena, b"x.i3d", &mut memory, &mut |owner, _| {
                loaded(owner, 3)
            })
            .unwrap_err();
        assert!(
            matches!(
                error,
                AnimCacheCreateError::Cache(MissionCacheError::ArrayAllocationUnavailable)
            ),
            "{error:?}"
        );
        assert_eq!(arena.animation_sets().live_count(), 0);
        assert_eq!(cache.len(MissionCacheKind::Animation), 0);
        assert!(cache.is_interrupted(MissionCacheKind::Animation));
    }

    #[test]
    fn full_cache_evicts_the_first_unheld_item() {
        let mut memory = CpuMissionCacheMemory::default();
        let mut arena = ModelArena::default();
        let mut cache = cache_with_dirs(&[b"Anims"], &mut memory);
        put(&mut cache.caches[ANIM_SLOT].header, 0x24, 2);
        let mut open = |owner: &mut AnimationSetOwner, _: &[u8]| loaded(owner, 1);
        let a = create(&mut cache, &mut arena, &mut memory, b"a.i3d", &mut open)
            .set
            .unwrap();
        let b = create(&mut cache, &mut arena, &mut memory, b"b.i3d", &mut open)
            .set
            .unwrap();
        // The caller keeps `a`; `b` is held by the cache alone.
        arena.animation_sets_mut().release(b).unwrap();
        let c = create(&mut cache, &mut arena, &mut memory, b"c.i3d", &mut open)
            .set
            .unwrap();
        assert!(arena.animation_sets().get(b).is_err());
        assert_eq!(cache.len(MissionCacheKind::Animation), 2);
        assert_eq!(arena.animation_sets().ref_count(a), Ok(2));
        assert_eq!(arena.animation_sets().ref_count(c), Ok(2));
        // With every item held, nothing is evicted and the list grows.
        let d = create(&mut cache, &mut arena, &mut memory, b"d.i3d", &mut open)
            .set
            .unwrap();
        assert_eq!(cache.len(MissionCacheKind::Animation), 3);
        for set in [a, c, d] {
            arena.animation_sets_mut().release(set).unwrap();
        }
        cache
            .destruct(MissionCacheKind::Animation, &mut arena, &mut memory)
            .unwrap();
        assert_eq!(arena.animation_sets().live_count(), 0);
        assert_eq!(memory.live_allocations(), 0);
    }
}
