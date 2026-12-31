//! Source-backed Game sound cache Open for Scene2 filename field 0x10.
//! The inlined call path is in Game.exe SHA256 08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27,
//! function 0x541030, branch 0x542db6..0x54307d. Native cached items own
//! real I3D_sound frames and derived source/voice state, not PCM data alone.
use super::*;
use crate::frame_sound::SoundKey;
use crate::runtime_audio::{AudioError, ISOUND_GENERIC, ISOUND_NOFILE};

/// Only an empty or space-only request in a regular cache directory denotes
/// no file. A supplied separator, control byte or malformed directory must
/// still reach the installation's normal path checks.
fn blank_sound_filename(name: &[u8], path: &str) -> bool {
    if !name.iter().all(|&b| b == b' ') || !path.is_ascii() || path.len() > 1024 {
        return false;
    }
    let Some((directory, leaf)) = path.rsplit_once('\\') else {
        return false;
    };
    leaf.as_bytes() == name
        && directory.split(['\\', '/']).all(|part| {
            !part.is_empty()
                && !part.ends_with(['.', ' '])
                && !part.bytes().any(|b| b == b':' || b.is_ascii_control())
        })
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SoundCachePhase {
    Lookup,
    RemoveDestination,
    DuplicateHit,
    Directory,
    SoundOpen,
    InsertEntry,
    Complete,
}
#[derive(Debug)]
pub struct SoundCacheOpenProgress {
    pub target: SoundKey,
    pub name: Vec<u8>,
    pub flags: u32,
    pub phase: SoundCachePhase,
    pub directory: usize,
    pub path: Option<Vec<u8>>,
    pub cached_source: Option<SoundKey>,
    pub sound_open_result: Option<i32>,
    attempt: u64,
}
#[derive(Debug)]
pub enum SoundCacheOpenError<E> {
    Cache(MissionCacheError<E>),
    Model(ModelError),
    Audio(AudioError),
    Unsupported { entry: u32, detail: &'static str },
}
impl<E> From<MissionCacheError<E>> for SoundCacheOpenError<E> {
    fn from(error: MissionCacheError<E>) -> Self {
        Self::Cache(error)
    }
}
impl<E> From<ModelError> for SoundCacheOpenError<E> {
    fn from(error: ModelError) -> Self {
        Self::Model(error)
    }
}
impl<E> From<AudioError> for SoundCacheOpenError<E> {
    fn from(error: AudioError) -> Self {
        Self::Audio(error)
    }
}
impl MissionCaches {
    pub fn sound_open_progress(&self) -> Option<&SoundCacheOpenProgress> {
        self.sound_open.as_ref()
    }
    /// Read-only check matching `begin_sound_open`'s cached-item lookup
    /// (`model_cache::matches_name`), with no cache or string allocation.
    pub fn sound_cache_contains_name(&self, name: &[u8]) -> Result<bool, StringError> {
        let slot = MissionCacheKind::Sound.slot();
        let name = &name[..name.iter().position(|&x| x == 0).unwrap_or(name.len())];
        for item in &self.caches[slot].items {
            let cached_rep = self.strings.string(item.name)?.rep;
            let cached = cached_rep
                .map(|rep| self.strings.rep(rep).map(|rep| rep.bytes.as_slice()))
                .transpose()?
                .unwrap_or(&[]);
            if cached.is_ascii() && model_cache::matches_name(cached, name) {
                return Ok(true);
            }
        }
        Ok(false)
    }
    fn erase_sound_item<B: CStrBackend>(
        &mut self,
        index: usize,
        backend: &mut B,
    ) -> Result<(), MissionCacheError<B::Error>> {
        let slot = MissionCacheKind::Sound.slot();
        let count = self.caches[slot].items.len();
        if index >= count {
            return Err(MissionCacheError::Interrupted);
        }
        for at in index..count - 1 {
            let source = self.caches[slot].items[at + 1].name;
            let destination = self.caches[slot].items[at].name;
            self.caches[slot].items[at].resource = self.caches[slot].items[at + 1].resource;
            if let Err(error) = self.strings.alias_into(destination, source, backend) {
                self.caches[slot].interrupted = true;
                return Err(MissionCacheError::Strings(error));
            }
        }
        let Some(tail) = self.caches[slot].items.last().map(|item| item.name) else {
            return Err(MissionCacheError::Interrupted);
        };
        if let Err(error) = self.strings.destruct_string(tail, backend) {
            self.caches[slot].interrupted = true;
            return Err(MissionCacheError::Strings(error));
        }
        self.caches[slot].items.pop();
        let begin = self.header_word(slot, 8);
        put(
            &mut self.caches[slot].header,
            12,
            begin + (count as u32 - 1) * 8,
        );
        Ok(())
    }
    fn begin_sound_open<B: CStrBackend + MissionMemoryDomain>(
        &mut self,
        arena: &ModelArena,
        target: SoundKey,
        name: &[u8],
        backend: &mut B,
    ) -> Result<Option<Vec<u8>>, SoundCacheOpenError<B::Error>> {
        self.bind(arena, backend)?;
        let slot = MissionCacheKind::Sound.slot();
        if self.caches[slot].destructed {
            return Err(MissionCacheError::Destructed.into());
        }
        if self.caches[slot].interrupted {
            return Err(MissionCacheError::Interrupted.into());
        }
        arena.sound(target)?;
        let name = &name[..name.iter().position(|&x| x == 0).unwrap_or(name.len())];
        if !name.is_ascii() {
            return Err(SoundCacheOpenError::Unsupported {
                entry: 0x542e9a,
                detail: "sound cache comparison requires original non-ASCII CRT locale",
            });
        }
        let attempt = self
            .sound_open
            .as_ref()
            .map_or(0, |progress| progress.attempt.wrapping_add(1));
        self.sound_open = Some(SoundCacheOpenProgress {
            target,
            name: name.to_vec(),
            flags: 0x10,
            phase: SoundCachePhase::Lookup,
            directory: 0,
            path: None,
            cached_source: None,
            sound_open_result: None,
            attempt,
        });
        if self.caches[slot]
            .items
            .iter()
            .any(|item| item.sound().is_none())
        {
            return Err(MissionCacheError::Interrupted.into());
        }
        if let Some(index) = self.caches[slot]
            .items
            .iter()
            .rposition(|item| item.sound() == Some(target.frame()))
        {
            if let Some(progress) = self.sound_open.as_mut() {
                progress.phase = SoundCachePhase::RemoveDestination;
            }
            // The cache removes its own destination item without Release.
            self.erase_sound_item(index, backend)?;
        }
        for index in 0..self.caches[slot].items.len() {
            let temporary = self
                .strings
                .create_null()
                .map_err(|e| MissionCacheError::Strings(e.into()))?;
            self.caches[slot].pending_names.push(temporary);
            if let Err(error) = self.strings.assign(temporary, Some(name), backend) {
                self.caches[slot].interrupted = true;
                return Err(MissionCacheError::Strings(error).into());
            }
            let key = self.caches[slot].items[index].name;
            let cached_rep = self
                .strings
                .string(key)
                .map_err(|e| MissionCacheError::Strings(e.into()))?
                .rep;
            let cached = cached_rep
                .map(|rep| self.strings.rep(rep).map(|rep| rep.bytes.as_slice()))
                .transpose()
                .map_err(|e| MissionCacheError::Strings(e.into()))?
                .unwrap_or(&[]);
            if !cached.is_ascii() {
                return Err(SoundCacheOpenError::Unsupported {
                    entry: 0x542e9a,
                    detail: "cached sound name requires original non-ASCII CRT locale",
                });
            }
            let request_rep = self
                .strings
                .string(temporary)
                .map_err(|e| MissionCacheError::Strings(e.into()))?
                .rep;
            let request = request_rep
                .map(|rep| self.strings.rep(rep).map(|rep| rep.bytes.as_slice()))
                .transpose()
                .map_err(|e| MissionCacheError::Strings(e.into()))?
                .unwrap_or(&[]);
            let hit = model_cache::matches_name(cached, request);
            self.strings
                .destruct_string(temporary, backend)
                .map_err(MissionCacheError::Strings)?;
            self.caches[slot]
                .pending_names
                .retain(|&key| key != temporary);
            if hit {
                let frame = self.caches[slot].items[index]
                    .sound()
                    .ok_or(MissionCacheError::Interrupted)?;
                let source = arena.sound_key(frame)?;
                let progress = self
                    .sound_open
                    .as_mut()
                    .ok_or(MissionCacheError::Interrupted)?;
                progress.phase = SoundCachePhase::DuplicateHit;
                progress.cached_source = Some(source);
                return Ok(None);
            }
        }
        self.next_sound_directory()
    }
    fn next_sound_directory<E>(&mut self) -> Result<Option<Vec<u8>>, SoundCacheOpenError<E>> {
        let progress = self
            .sound_open
            .as_mut()
            .ok_or(MissionCacheError::Interrupted)?;
        progress.phase = SoundCachePhase::Directory;
        let dirs = &self.caches[MissionCacheKind::Sound.slot()].dirs;
        let Some(&key) = dirs.get(progress.directory) else {
            progress
                .sound_open_result
                .get_or_insert(0x8000_0001u32 as i32);
            progress.phase = SoundCachePhase::Complete;
            return Ok(None);
        };
        let rep = self
            .strings
            .string(key)
            .map_err(|e| MissionCacheError::Strings(e.into()))?
            .rep;
        let mut path = rep
            .map(|rep| self.strings.rep(rep).map(|rep| rep.bytes.clone()))
            .transpose()
            .map_err(|e| MissionCacheError::Strings(e.into()))?
            .unwrap_or_default();
        path.extend_from_slice(&progress.name);
        progress.path = Some(path.clone());
        progress.phase = SoundCachePhase::SoundOpen;
        Ok(Some(path))
    }
    /// One entered native cache operation. A host Err interrupts the cache;
    /// original HRESULTs complete normally and preserve the executed prefix.
    pub fn open_static_sound<B: MissionCacheAllocator>(
        &mut self,
        arena: &mut ModelArena,
        installation: &lhr_assets::Installation,
        target: SoundKey,
        name: &[u8],
        backend: &mut B,
    ) -> Result<i32, SoundCacheOpenError<B::Error>> {
        let previous_attempt = self.sound_open.as_ref().map(|progress| progress.attempt);
        let result = self.open_static_sound_inner(arena, installation, target, name, backend);
        let entered = self.sound_open.as_ref().map(|progress| progress.attempt) != previous_attempt;
        if entered && result.is_err() {
            self.caches[MissionCacheKind::Sound.slot()].interrupted = true;
        }
        result
    }
    fn open_static_sound_inner<B: MissionCacheAllocator>(
        &mut self,
        arena: &mut ModelArena,
        installation: &lhr_assets::Installation,
        target: SoundKey,
        name: &[u8],
        backend: &mut B,
    ) -> Result<i32, SoundCacheOpenError<B::Error>> {
        let audio = arena.host_sound_backend()?.audio.clone();
        let mut path = self.begin_sound_open(arena, target, name, backend)?;
        let target_id = arena.sound(target)?.audio_id().clone();
        if self
            .sound_open
            .as_ref()
            .is_some_and(|progress| progress.phase == SoundCachePhase::DuplicateHit)
        {
            let source = self
                .sound_open
                .as_ref()
                .and_then(|progress| progress.cached_source)
                .ok_or(MissionCacheError::Interrupted)?;
            let source_id = arena.sound(source)?.audio_id().clone();
            let _open_result = audio.reopen_cached_sound(&target_id, &source_id, installation)?;
            let progress = self
                .sound_open
                .as_mut()
                .ok_or(MissionCacheError::Interrupted)?;
            progress.sound_open_result = Some(0);
            progress.phase = SoundCachePhase::Complete;
            return Ok(0);
        }
        let slot = MissionCacheKind::Sound.slot();
        while let Some(bytes) = path {
            let temporary = self
                .strings
                .create_null()
                .map_err(|e| MissionCacheError::Strings(e.into()))?;
            self.caches[slot].pending_names.push(temporary);
            self.strings
                .assign(temporary, Some(&bytes), backend)
                .map_err(MissionCacheError::Strings)?;
            if self
                .strings
                .string(temporary)
                .map_err(|e| MissionCacheError::Strings(e.into()))?
                .rep
                .is_none()
            {
                return Err(SoundCacheOpenError::Unsupported {
                    entry: 0x542f2f,
                    detail: "null concatenated sound path requires native fault domain",
                });
            }
            let path_str =
                std::str::from_utf8(&bytes).map_err(|_| SoundCacheOpenError::Unsupported {
                    entry: 0x542f2f,
                    detail: "sound path outside original ASCII admission",
                })?;
            // mafia-re 2a0d9f5 game/I3D_cache.h:242-259 and
            // ls3df/ISound/IS_source.cpp:63-67. Even a blank name reaches
            // each directory. It cannot be passed to host file I/O.
            let request = &self
                .sound_open
                .as_ref()
                .ok_or(MissionCacheError::Interrupted)?
                .name;
            let source = if blank_sound_filename(request, path_str) {
                audio.open_blank_sound_source(&target_id, path_str, 0x10)?
            } else {
                audio.open_sound_source(&target_id, path_str, 0x10, installation)?
            };
            // I3D_sound::Open maps a source miss to I3DERR_GENERIC. An
            // empty directory list still returns the cache's I3DERR_NOFILE.
            // mafia-re 2a0d9f5 ls3df/I3D/frames/I3d_sound.cpp:100-127.
            let result = match source {
                ISOUND_NOFILE => ISOUND_GENERIC,
                result => result,
            };
            self.strings
                .destruct_string(temporary, backend)
                .map_err(MissionCacheError::Strings)?;
            self.caches[slot]
                .pending_names
                .retain(|&key| key != temporary);
            {
                let progress = self
                    .sound_open
                    .as_mut()
                    .ok_or(MissionCacheError::Interrupted)?;
                progress.sound_open_result = Some(result);
                if result < 0 {
                    if [0x8000_0002u32 as i32, 0x8000_000au32 as i32].contains(&result) {
                        progress.phase = SoundCachePhase::Complete;
                        return Ok(result);
                    }
                    progress.directory += 1;
                } else {
                    progress.phase = SoundCachePhase::InsertEntry;
                }
            }
            if result < 0 {
                path = self.next_sound_directory()?;
                continue;
            }
            let limit = self.caches[slot]
                .header
                .get(0x24..0x28)
                .and_then(|bytes| bytes.try_into().ok())
                .map_or(0, u32::from_le_bytes) as usize;
            if self.caches[slot].items.len() >= limit {
                let mut evict = None;
                for (index, item) in self.caches[slot].items.iter().enumerate() {
                    let frame = item.sound().ok_or(MissionCacheError::Interrupted)?;
                    if arena.frame(frame)?.references == 1 {
                        evict = Some(index);
                        break;
                    }
                }
                if let Some(index) = evict {
                    let frame = self.caches[slot].items[index]
                        .sound()
                        .ok_or(MissionCacheError::Interrupted)?;
                    arena.release(frame)?;
                    self.erase_sound_item(index, backend)?;
                }
            }
            self.append_empty_sound_item(backend)?;
            let item_name = self.caches[slot]
                .items
                .last()
                .ok_or(MissionCacheError::Interrupted)?
                .name;
            self.strings
                .assign(item_name, Some(name), backend)
                .map_err(MissionCacheError::Strings)?;
            // Native virtual CreateNew calls the same driver's type-4 factory.
            // A failed registration leaves a real pending creator reference.
            let cached = match arena.create_owned_sound_frame() {
                Ok(cached) => cached,
                Err(failure) => {
                    if let Some(progress) = self.sound_open.as_mut() {
                        progress.cached_source = failure.frame;
                    }
                    return Err(SoundCacheOpenError::Model(failure.error));
                }
            };
            if let Some(progress) = self.sound_open.as_mut() {
                progress.cached_source = Some(cached);
            }
            let cached_id = arena.sound(cached)?.audio_id().clone();
            let _copy_open = audio.reopen_cached_sound(&cached_id, &target_id, installation)?;
            self.caches[slot]
                .items
                .last_mut()
                .ok_or(MissionCacheError::Interrupted)?
                .resource = Some(CacheResource::Sound(cached.frame()));
            if let Some(progress) = self.sound_open.as_mut() {
                progress.phase = SoundCachePhase::Complete;
            }
            return Ok(result);
        }
        Ok(self
            .sound_open
            .as_ref()
            .and_then(|progress| progress.sound_open_result)
            .unwrap_or(0x8000_0001u32 as i32))
    }
    /// Native vector growth copies each live name owner, appends a null
    /// unfinished item, then publishes end/capacity words before assignment.
    fn append_empty_sound_item<B: MissionCacheAllocator>(
        &mut self,
        backend: &mut B,
    ) -> Result<(), SoundCacheOpenError<B::Error>> {
        let slot = MissionCacheKind::Sound.slot();
        let count =
            u32::try_from(self.caches[slot].items.len()).map_err(|_| MissionCacheError::Extent)?;
        let begin = self.header_word(slot, 8);
        let end = self.header_word(slot, 12);
        let capacity = self.header_word(slot, 16);
        if !self.caches[slot].header_available || capacity.wrapping_sub(end) < 8 {
            let bytes = count
                .checked_add(count.max(1))
                .and_then(|n| n.checked_mul(8))
                .ok_or(MissionCacheError::Extent)?;
            let pointer = backend
                .allocate_cache_array(bytes)
                .map_err(MissionCacheError::Array)?
                .ok_or(MissionCacheError::ArrayAllocationUnavailable)?;
            self.caches[slot].pending_arrays.push((pointer, bytes));
            if pointer == 0
                || pointer.checked_add(bytes).is_none()
                || self.strings.owns_allocation(u64::from(pointer))
            {
                return Err(MissionCacheError::InvalidArrayAllocation.into());
            }
            let mut copies = Vec::new();
            for item in &self.caches[slot].items {
                let name = self
                    .strings
                    .copy_string(item.name)
                    .map_err(|e| MissionCacheError::Strings(e.into()))?;
                self.caches[slot].pending_names.push(name);
                copies.push(CacheItem {
                    resource: item.resource,
                    name,
                });
            }
            let key = self
                .strings
                .create_null()
                .map_err(|e| MissionCacheError::Strings(e.into()))?;
            self.caches[slot].pending_names.push(key);
            copies.push(CacheItem {
                resource: None,
                name: key,
            });
            for item in &self.caches[slot].items {
                self.strings
                    .destruct_string(item.name, backend)
                    .map_err(MissionCacheError::Strings)?;
            }
            backend
                .free_cache_array(begin)
                .map_err(MissionCacheError::Array)?;
            put(&mut self.caches[slot].header, 16, pointer + bytes);
            put(&mut self.caches[slot].header, 8, pointer);
            put(&mut self.caches[slot].header, 12, pointer + (count + 1) * 8);
            self.caches[slot].items = copies;
            self.caches[slot]
                .pending_arrays
                .retain(|&(base, _)| base != pointer);
            let names: Vec<_> = self.caches[slot]
                .items
                .iter()
                .map(|item| item.name)
                .collect();
            self.caches[slot]
                .pending_names
                .retain(|name| !names.contains(name));
            self.caches[slot].header_available = true;
        } else {
            let key = self
                .strings
                .create_null()
                .map_err(|e| MissionCacheError::Strings(e.into()))?;
            self.caches[slot].items.push(CacheItem {
                resource: None,
                name: key,
            });
            let begin = self.header_word(slot, 8);
            let new_count = self.caches[slot].items.len() as u32;
            put(&mut self.caches[slot].header, 12, begin + new_count * 8);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::driver_scene::DriverSceneOwner;
    use crate::runtime_audio::RuntimeAudio;

    #[test]
    fn cache_duplicate_reopens_source_preserving_each_destination_frame_and_parameters() {
        let path = std::env::temp_dir().join(format!(
            "lhr-sound-cache-{}-{}",
            std::process::id(),
            crate::frame_lookup::incarnation()
        ));
        std::fs::create_dir_all(path.join("Sounds")).unwrap();
        let mut wav = b"RIFF".to_vec();
        wav.extend(52u32.to_le_bytes());
        wav.extend(b"WAVEfmt ");
        wav.extend(16u32.to_le_bytes());
        wav.extend(1u16.to_le_bytes());
        wav.extend(1u16.to_le_bytes());
        wav.extend(4u32.to_le_bytes());
        wav.extend(8u32.to_le_bytes());
        wav.extend(2u16.to_le_bytes());
        wav.extend(16u16.to_le_bytes());
        wav.extend(b"data");
        wav.extend(16u32.to_le_bytes());
        wav.extend([1000i16; 8].into_iter().flat_map(i16::to_le_bytes));
        std::fs::write(path.join("Sounds/a.wav"), wav).unwrap();
        let installation = lhr_assets::Installation::open(&path).unwrap();
        let audio = RuntimeAudio::default();
        let mut arena = ModelArena::default();
        let mut driver = DriverSceneOwner::default();
        driver.bind_host_sound_backend(&mut arena, &audio).unwrap();
        let mut caches = MissionCaches::empty().unwrap();
        let mut memory = CpuMissionCacheMemory::default();
        caches
            .add_dir(MissionCacheKind::Sound, b"Sounds", &mut memory)
            .unwrap();
        let first = arena.create_owned_sound_frame().unwrap();
        arena.set_frame_name(first.frame(), Some(b"first")).unwrap();
        audio
            .sound_virtual(first.frame().0, 0x68, &[0.25f32.to_bits()])
            .unwrap();
        assert_eq!(
            caches
                .open_static_sound(&mut arena, &installation, first, b"a.wav", &mut memory)
                .unwrap(),
            0
        );
        let cached = caches.sound_open_progress().unwrap().cached_source.unwrap();
        assert!(arena.frame(cached.frame()).unwrap().name_bytes.is_empty());
        assert_eq!(audio.sound(cached.frame().0).unwrap().volume, 1.0);
        // Once cached, Open shares the original source even after its file is gone.
        std::fs::remove_file(path.join("Sounds/a.wav")).unwrap();
        let second = arena.create_owned_sound_frame().unwrap();
        arena
            .set_frame_name(second.frame(), Some(b"second"))
            .unwrap();
        audio
            .sound_virtual(second.frame().0, 0x68, &[0.75f32.to_bits()])
            .unwrap();
        audio.sound_virtual(second.frame().0, 0x58, &[1]).unwrap();
        audio
            .sound_virtual(second.frame().0, 0x74, &[1.5f32.to_bits()])
            .unwrap();
        assert_eq!(
            caches
                .open_static_sound(&mut arena, &installation, second, b"a.wav", &mut memory)
                .unwrap(),
            0
        );
        assert_eq!(
            arena.frame(second.frame()).unwrap().name_bytes.as_slice(),
            b"second"
        );
        let state = audio.sound(second.frame().0).unwrap();
        assert_eq!(
            (state.volume, state.frequency, state.sound_type),
            (0.75, 1.5, 1)
        );
        assert!(std::sync::Arc::ptr_eq(
            state.source.as_ref().unwrap(),
            audio
                .sound(first.frame().0)
                .unwrap()
                .source
                .as_ref()
                .unwrap()
        ));
        // Equal names used to fail base Duplicate and poison the whole cache.
        let same_name = arena.create_owned_sound_frame().unwrap();
        arena
            .set_frame_name(same_name.frame(), Some(b"first"))
            .unwrap();
        assert_eq!(
            caches
                .open_static_sound(&mut arena, &installation, same_name, b"a.wav", &mut memory)
                .unwrap(),
            0
        );
        assert!(!caches.is_interrupted(MissionCacheKind::Sound));
        drop(state);
        for frame in [first, second, same_name] {
            arena.release(frame.frame()).unwrap();
        }
        assert_eq!(audio.live_voice_count().unwrap(), 1);
        assert_eq!(audio.live_source_count().unwrap(), 1);
        caches
            .destruct(MissionCacheKind::Sound, &mut arena, &mut memory)
            .unwrap();
        assert_eq!(audio.live_voice_count().unwrap(), 0);
        assert_eq!(audio.live_source_count().unwrap(), 0);
        std::fs::remove_dir_all(path).unwrap();
    }
}

#[cfg(test)]
#[path = "mission_sound_cache_identity_tests.rs"]
mod identity_tests;
