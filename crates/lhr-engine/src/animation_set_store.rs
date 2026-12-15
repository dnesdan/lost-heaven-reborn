//! Driver-owned `I3D_animation_set` objects and their production file open
//! (PC LS3DF.dll e211c85009440d6c032f2074d79184f074a9a046574648745c2594b4cef178a6).
//!
//! [`AnimationSetArena`] holds every set `I3D_driver::CreateAnimationSet`
//! (LS3DF 0x192c0) made, addressed by never-reused [`AnimationSetKey`]s; the
//! reference count stays the set's own (`AnimationSetOwner::refcount`), and
//! `Release` (0x48b0) frees the slot at zero. Holders (the anim cache, a
//! caller between `Create` and `Release`) keep keys, never host pointers.
//!
//! [`open_animation_set_from_installation`] is `I3D_animation_set::Open`
//! (0x4900) over the installation: `LoadAnimation` (0x60840) and
//! `LoadAnimation5ds` (0x61800) read the `.5ds` through `dtaOpen`, here
//! [`lhr_assets::Installation::read_optional_original_path`], and the loaded
//! block is relocated by [`animation_set_data_from_image`]. That block is the
//! native image (mafia-re c894500 ls3df/I3D/anim/I3d_animation.h:25-32:
//! `u16 num_anims`, `u16 end_time`, then per frame a name offset and a keys
//! offset into the block). `lhr_assets::animation::parse_5ds` is not used: it
//! decodes channels into host tracks, rejects note tracks and filters
//! position values, which is not what `Open` keeps; the native word image
//! stays authoritative here.
#![forbid(unsafe_code)]

use crate::animation_set_keys::{
    open_animation_set, release_animation_set, AnimationSetData, AnimationSetOwner, DbgBackend,
    DeleteBackend, FrameAnim, LoadBackend, OpenError,
};
use crate::host_message_pump::HostMessagePump;
use crate::scene_file_load::{load_animation, load_animation_5ds, LoadFileBackend, LoadStatus};

/// Owner-scoped identity of one driver-created animation set. Keys are never
/// reused, so a released key stays stale.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct AnimationSetKey(u32);

/// High-bit tag distinguishing driver-heap [`AnimationSetKey`] identities inside
/// [`crate::interpolator::AnimSetId`] from host/live `Arc` animation identities.
pub(crate) const DRIVER_ANIM_SET_TAG: u32 = 0x8000_0000;

impl AnimationSetKey {
    /// Nonzero [`crate::interpolator::AnimSetId`] encoding this driver set key.
    pub(crate) fn to_anim_set_id(self) -> Option<crate::interpolator::AnimSetId> {
        if self.0 >= DRIVER_ANIM_SET_TAG - 1 {
            return None;
        }
        Some(crate::interpolator::AnimSetId(
            DRIVER_ANIM_SET_TAG | (self.0 + 1),
        ))
    }

    /// Decode a driver set key from a tagged [`crate::interpolator::AnimSetId`].
    pub(crate) fn from_anim_set_id(id: crate::interpolator::AnimSetId) -> Option<Self> {
        if id.0 & DRIVER_ANIM_SET_TAG == 0 {
            return None;
        }
        let payload = id.0 & !DRIVER_ANIM_SET_TAG;
        payload.checked_sub(1).map(Self)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AnimationSetArenaError {
    /// The key names a set already deleted by its last `Release`.
    Stale(AnimationSetKey),
}

/// The driver's animation-set heap.
#[derive(Debug, Default)]
pub struct AnimationSetArena {
    slots: Vec<Option<AnimationSetOwner>>,
}

impl AnimationSetArena {
    /// `I3D_driver::CreateAnimationSet` (LS3DF 0x192c0, mafia-re c894500
    /// ls3df/I3D/I3d_driver.cpp:1405-1408): a fresh set from the 0x4890
    /// constructor, its one reference the caller's.
    pub fn create(&mut self) -> AnimationSetKey {
        let key = AnimationSetKey(self.slots.len() as u32);
        self.slots.push(Some(AnimationSetOwner::new()));
        key
    }

    pub fn get(&self, key: AnimationSetKey) -> Result<&AnimationSetOwner, AnimationSetArenaError> {
        self.slots
            .get(key.0 as usize)
            .and_then(Option::as_ref)
            .ok_or(AnimationSetArenaError::Stale(key))
    }

    pub fn get_mut(
        &mut self,
        key: AnimationSetKey,
    ) -> Result<&mut AnimationSetOwner, AnimationSetArenaError> {
        self.slots
            .get_mut(key.0 as usize)
            .and_then(Option::as_mut)
            .ok_or(AnimationSetArenaError::Stale(key))
    }

    /// The caches' inline `AddRef` (`set->ref++`, mafia-re c894500
    /// game/I3D_cache.h:51-54); returns the new count.
    pub fn add_ref(&mut self, key: AnimationSetKey) -> Result<i32, AnimationSetArenaError> {
        let set = self.get_mut(key)?;
        set.refcount = set.refcount.wrapping_add(1);
        Ok(set.refcount)
    }

    /// The set's reference count (`GetRefCount`, game/I3D_cache.h:38-41).
    pub fn ref_count(&self, key: AnimationSetKey) -> Result<i32, AnimationSetArenaError> {
        Ok(self.get(key)?.refcount)
    }

    /// `I3D_animation_set::Release` (LS3DF 0x48b0) through
    /// [`release_animation_set`]; at zero the set and its data are deleted
    /// and the slot goes stale. The underflow message is a debugger print.
    pub fn release(&mut self, key: AnimationSetKey) -> Result<i32, AnimationSetArenaError> {
        struct Delete {
            deleted: bool,
        }
        impl DbgBackend for Delete {
            fn dbg(&mut self, _prefix: &'static str, _this_id: u32, _index: u32) {}
        }
        impl DeleteBackend for Delete {
            fn delete_data(&mut self, _words: usize) {}
            fn delete_self(&mut self) {
                self.deleted = true;
            }
        }
        let set = self.get_mut(key)?;
        let mut backend = Delete { deleted: false };
        let count = release_animation_set(set, key.0, &mut backend);
        if backend.deleted {
            self.slots[key.0 as usize] = None;
        }
        Ok(count)
    }

    /// Sets not yet deleted by their last `Release`.
    pub fn live_count(&self) -> usize {
        self.slots.iter().filter(|slot| slot.is_some()).count()
    }
}

fn word_at(image: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes([*image.get(at)?, *image.get(at + 1)?]))
}

fn dword_at(image: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes([
        *image.get(at)?,
        *image.get(at + 1)?,
        *image.get(at + 2)?,
        *image.get(at + 3)?,
    ]))
}

/// The relocation half of `I3D_animation_set::Open` (LS3DF 0x4900, mafia-re
/// c894500 ls3df/I3D/anim/I3d_animation.cpp:66-75): the `num_anims * 2`
/// table words become the frames' names and keys inside the block. A name
/// runs to its NUL; a frame's key words run from its offset to the next
/// greater table offset or the block's end (where the next record starts),
/// as the key functions read them in place. The string-note rebase that
/// follows in `Open` needs no host pointer and is validated by
/// [`open_animation_set`]. Disclosed hardening: an offset or name outside the
/// block, which native would dereference, is refused as
/// [`OpenError::CorruptImage`].
pub fn animation_set_data_from_image(image: &[u8]) -> Result<AnimationSetData, OpenError> {
    let num_anims = word_at(image, 0).ok_or(OpenError::CorruptImage)?;
    let end_time = word_at(image, 2).ok_or(OpenError::CorruptImage)?;
    let mut table = Vec::with_capacity(usize::from(num_anims));
    for index in 0..usize::from(num_anims) {
        let name = dword_at(image, 4 + index * 8).ok_or(OpenError::CorruptImage)? as usize;
        let keys = dword_at(image, 8 + index * 8).ok_or(OpenError::CorruptImage)? as usize;
        if name >= image.len() || keys >= image.len() {
            return Err(OpenError::CorruptImage);
        }
        table.push((name, keys));
    }
    let mut anims = Vec::with_capacity(table.len());
    for &(name, keys) in &table {
        let length = image[name..]
            .iter()
            .position(|&byte| byte == 0)
            .ok_or(OpenError::CorruptImage)?;
        let end = table
            .iter()
            .flat_map(|&(n, k)| [n, k])
            .filter(|&offset| offset > keys)
            .min()
            .unwrap_or(image.len());
        let keys_words = image[keys..end]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&pair| u16::from_le_bytes(pair))
            .collect();
        anims.push(FrameAnim {
            frame_name: image[name..name + length].to_vec(),
            keys_words,
            guard_lo: 0,
            guard_hi: 0,
        });
    }
    Ok(AnimationSetData {
        num_anims,
        end_time,
        anims,
    })
}

/// `dtaOpen`/`dtaRead`/`dtaClose` over the installation for LS3DF's file
/// loaders (`LoadAnimation5ds` here, `LoadShadowImage` in
/// [`crate::shadow_def_store`]). One open handle at a time, as each image
/// loader uses. A host read error is kept for the caller and never becomes
/// `I3DERR_NOFILE`. A short read is refused too: the native image loaders
/// ignore `dtaRead`'s count and go on with stale buffer bytes (mafia-re
/// c894500 ls3df/I3D/load/Load5ds.cpp:22-49, load4ds.cpp:305-365), which no
/// host result reproduces, so the loaders' `FILECORRUPTED` for it never
/// reaches a caller's result branch. `ProcessWinMessages` goes to the
/// session's [`HostMessagePump`]; `dtaDelete`, the deadlock wait's clock and
/// progress reports are not owned here and are kept as refusals.
pub(crate) struct InstallationLoadFiles<'a> {
    installation: &'a lhr_assets::Installation,
    pump: &'a mut HostMessagePump,
    /// The guarded entry (`LoadAnimation`, `LoadShadow`) and its image
    /// loader, named in refusals.
    loader: &'static str,
    image_loader: &'static str,
    open: Option<(Vec<u8>, usize)>,
    host_error: Option<String>,
    clock_reads: u32,
}

impl<'a> InstallationLoadFiles<'a> {
    pub(crate) fn new(
        installation: &'a lhr_assets::Installation,
        pump: &'a mut HostMessagePump,
        loader: &'static str,
        image_loader: &'static str,
    ) -> Self {
        Self {
            installation,
            pump,
            loader,
            image_loader,
            open: None,
            host_error: None,
            clock_reads: 0,
        }
    }

    pub(crate) fn refuse(&mut self, what: String) {
        self.host_error.get_or_insert(what);
    }

    /// The first host fault met, which no HRESULT stands in for.
    pub(crate) fn take_host_error(&mut self) -> Option<String> {
        self.host_error.take()
    }
}

impl LoadFileBackend for InstallationLoadFiles<'_> {
    fn open(&mut self, name: &str) -> i32 {
        match self.installation.read_optional_original_path(name) {
            Ok(Some(bytes)) => {
                self.open = Some((bytes, 0));
                1
            }
            Ok(None) => -1,
            Err(error) => {
                self.refuse(format!("dtaOpen {name}: {error}"));
                -1
            }
        }
    }
    fn read(&mut self, h: i32, n: usize) -> Option<Vec<u8>> {
        let (bytes, at) = self.open.as_mut().filter(|_| h == 1)?;
        let end = at.saturating_add(n).min(bytes.len());
        let out = bytes[*at..end].to_vec();
        *at = end;
        if out.len() != n {
            self.refuse(format!(
                "dtaRead short read ({} of {n} bytes); native {} ignores the count",
                out.len(),
                self.image_loader
            ));
        }
        Some(out)
    }
    fn close(&mut self, _h: i32) {
        self.open = None;
    }
    fn delete(&mut self, name: &str) {
        self.refuse(format!(
            "dtaDelete {name} is not owned by the installation reader"
        ));
    }
    /// Refused; the two reads it returns (0, then `u32::MAX`) only end the
    /// wait loop so the refusal surfaces instead of spinning.
    fn now_ms(&mut self) -> u32 {
        self.refuse(format!(
            "{} deadlock wait (timeGetTime) is not owned",
            self.loader
        ));
        self.clock_reads += 1;
        if self.clock_reads == 1 {
            0
        } else {
            u32::MAX
        }
    }
    fn pump_messages(&mut self) {
        if let Err(error) = self.pump.process_win_messages() {
            self.refuse(error);
        }
    }
    fn progress(&mut self, _id: u32, _bits: u32, _step: u32) {
        self.refuse(format!("{} progress callback is not owned", self.loader));
    }
    /// The loaders' `dbgPrintf`s: debugger output only.
    fn log(&mut self, _msg: &'static str) {}
}

struct InstallationAnimationLoad<'a, 'b> {
    files: InstallationLoadFiles<'a>,
    loading_anim: &'b mut bool,
    image: Option<Vec<u8>>,
    relocation: Option<OpenError>,
}

impl DeleteBackend for InstallationAnimationLoad<'_, '_> {
    /// `Close`'s `delete[] data`: the host block is dropped with the data.
    fn delete_data(&mut self, _words: usize) {}
    fn delete_self(&mut self) {
        self.files
            .refuse("I3D_animation_set::Open never deletes the set".into());
    }
}

impl LoadBackend for InstallationAnimationLoad<'_, '_> {
    fn load_animation(&mut self, file: &[u8], _flags: u32) -> i32 {
        let Ok(name) = std::str::from_utf8(file) else {
            self.files
                .refuse("LoadAnimation file name outside the ASCII admission".into());
            return LoadStatus::InvalidParams.as_u32() as i32;
        };
        let image = &mut self.image;
        load_animation(
            &mut self.files,
            self.loading_anim,
            name,
            true,
            &|files, name| load_animation_5ds(files, name, None),
            &mut |data| *image = Some(data),
        )
        .as_u32() as i32
    }
    fn loaded_image(&mut self) -> Option<AnimationSetData> {
        let image = self.image.take()?;
        match animation_set_data_from_image(&image) {
            Ok(data) => Some(data),
            Err(error) => {
                self.relocation = Some(error);
                None
            }
        }
    }
}

/// `I3D_animation_set::Open(file, flags, NULL, NULL)` over the installation:
/// the native HRESULT, or `Err` for a host fault (an unreadable archive, an
/// unowned loader dependency, a block the relocation refuses), which no
/// HRESULT stands in for. `loading_anim` is LS3DF's `loadingAnim` flag and
/// `pump` receives `LoadAnimation`'s `ProcessWinMessages`.
pub fn open_animation_set_from_installation(
    set: &mut AnimationSetOwner,
    file: &str,
    flags: u32,
    installation: &lhr_assets::Installation,
    loading_anim: &mut bool,
    pump: &mut HostMessagePump,
) -> Result<i32, String> {
    let mut backend = InstallationAnimationLoad {
        files: InstallationLoadFiles::new(installation, pump, "LoadAnimation", "LoadAnimation5ds"),
        loading_anim,
        image: None,
        relocation: None,
    };
    let result = open_animation_set(set, file.as_bytes(), flags, &mut backend);
    if let Some(error) = backend.files.take_host_error() {
        return Err(format!("I3D_animation_set::Open {file}: {error}"));
    }
    match result {
        Ok(code) => Ok(code as i32),
        Err(OpenError::Loader(code)) => Ok(code),
        Err(OpenError::CorruptImage) => Err(format!(
            "I3D_animation_set::Open {file}: loaded block refused ({:?})",
            backend.relocation.unwrap_or(OpenError::CorruptImage)
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(end_time: u16, frames: &[(&[u8], &[u16])]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&(frames.len() as u16).to_le_bytes());
        out.extend_from_slice(&end_time.to_le_bytes());
        let table = out.len();
        out.resize(table + frames.len() * 8, 0);
        for (index, (name, keys)) in frames.iter().enumerate() {
            let name_at = out.len() as u32;
            out.extend_from_slice(name);
            out.push(0);
            if out.len() % 2 == 1 {
                out.push(0);
            }
            let keys_at = out.len() as u32;
            for word in keys.iter() {
                out.extend_from_slice(&word.to_le_bytes());
            }
            out[table + index * 8..table + index * 8 + 4].copy_from_slice(&name_at.to_le_bytes());
            out[table + index * 8 + 4..table + index * 8 + 8]
                .copy_from_slice(&keys_at.to_le_bytes());
        }
        out
    }

    #[test]
    fn relocation_keeps_names_keys_and_end_time() {
        let block = image(29, &[(b"volant", &[0x2, 0, 1, 7]), (b"b", &[0x4, 0])]);
        let data = animation_set_data_from_image(&block).unwrap();
        assert_eq!((data.num_anims, data.end_time), (2, 29));
        assert_eq!(data.anims[0].frame_name, b"volant");
        // The first frame's words end where the second record's name starts.
        assert_eq!(data.anims[0].keys_words, vec![0x2, 0, 1, 7]);
        assert_eq!(data.anims[1].frame_name, b"b");
        assert_eq!(data.anims[1].keys_words, vec![0x4, 0]);
        let mut set = AnimationSetOwner::new();
        set.data = Some(data);
        // GetEndTime (0x4a20): end_time * 40 ms.
        assert_eq!(set.end_time_ms(), 1160);
    }

    #[test]
    fn relocation_refuses_offsets_outside_the_block() {
        let mut block = image(1, &[(b"a", &[0, 0])]);
        block[8..12].copy_from_slice(&1000u32.to_le_bytes());
        assert_eq!(
            animation_set_data_from_image(&block),
            Err(OpenError::CorruptImage)
        );
        assert_eq!(
            animation_set_data_from_image(&[1, 0]),
            Err(OpenError::CorruptImage)
        );
        let mut unterminated = image(1, &[(b"a", &[])]);
        unterminated.truncate(13);
        assert_eq!(
            animation_set_data_from_image(&unterminated),
            Err(OpenError::CorruptImage)
        );
    }

    #[test]
    fn arena_counts_references_and_deletes_at_zero() {
        let mut arena = AnimationSetArena::default();
        let a = arena.create();
        let b = arena.create();
        assert_ne!(a, b);
        assert_eq!(arena.live_count(), 2);
        // CreateAnimationSet (0x192c0): a fresh 0x4890-constructed set.
        let fresh = arena.get(a).unwrap();
        assert_eq!(
            (fresh.vtable_ls3df, fresh.refcount, fresh.options),
            (0x1009_b3e0, 1, crate::animation_set_keys::ANIM_ONCE)
        );
        assert!(fresh.data.is_none());
        assert_eq!(arena.add_ref(a), Ok(2));
        assert_eq!(arena.release(a), Ok(1));
        assert_eq!(arena.live_count(), 2);
        assert_eq!(arena.release(a), Ok(0));
        assert_eq!(arena.live_count(), 1);
        assert_eq!(arena.release(a), Err(AnimationSetArenaError::Stale(a)));
        assert_eq!(arena.ref_count(b), Ok(1));
    }

    fn installation_with(
        files: &[(&str, &[u8])],
    ) -> (std::path::PathBuf, lhr_assets::Installation) {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let root = std::env::temp_dir().join(format!(
            "lhr-anim-set-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        for (path, bytes) in files {
            let path = root.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, bytes).unwrap();
        }
        std::fs::create_dir_all(&root).unwrap();
        let installation = lhr_assets::Installation::open(&root).unwrap();
        (root, installation)
    }

    fn five_ds(payload: &[u8]) -> Vec<u8> {
        let mut out = b"5DS\0".to_vec();
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&[0; 8]);
        out.extend_from_slice(&(payload.len() as i32).to_le_bytes());
        out.extend_from_slice(payload);
        out
    }

    #[test]
    fn installation_open_rewrites_extension_and_reports_hresults() {
        use crate::host_message_pump::HostMessagePumpMode;
        let payload = image(3, &[(b"x", &[0x2, 0])]);
        let (root, installation) = installation_with(&[
            ("anims/Wheel.5ds", &five_ds(&payload)),
            ("anims/Bad.5ds", b"4DS\0"),
            ("anims/Short.5ds", b"5DS\0\x14"),
        ]);
        let mut busy = false;
        let mut pump = HostMessagePump::default();
        let mut set = AnimationSetOwner::new();
        // LoadAnimation's ProcessWinMessages needs a selected host mode.
        let unselected = open_animation_set_from_installation(
            &mut set,
            "Anims\\Wheel.I3D",
            0,
            &installation,
            &mut busy,
            &mut pump,
        )
        .unwrap_err();
        assert!(unselected.contains("ProcessWinMessages"), "{unselected}");
        busy = false;
        pump.select(HostMessagePumpMode::NoWindow).unwrap();
        let mut set = AnimationSetOwner::new();
        assert_eq!(
            open_animation_set_from_installation(
                &mut set,
                "Anims\\Wheel.I3D",
                0,
                &installation,
                &mut busy,
                &mut pump
            ),
            Ok(0)
        );
        assert_eq!(set.end_time_ms(), 120);
        assert!(!busy);
        // One empty drain per LoadAnimation on the non-deadlock path.
        assert_eq!(pump.counts().empty_drains, 1);
        let mut missing = AnimationSetOwner::new();
        assert_eq!(
            open_animation_set_from_installation(
                &mut missing,
                "Anims\\None.I3D",
                0,
                &installation,
                &mut busy,
                &mut pump
            ),
            Ok(LoadStatus::NoFile.as_u32() as i32)
        );
        assert!(missing.data.is_none());
        assert_eq!(
            open_animation_set_from_installation(
                &mut missing,
                "Anims\\Bad.I3D",
                0,
                &installation,
                &mut busy,
                &mut pump
            ),
            Ok(LoadStatus::FileCorrupted.as_u32() as i32)
        );
        assert_eq!(pump.counts().empty_drains, 3);
        // A short read is a host fault, not FILECORRUPTED.
        let short = open_animation_set_from_installation(
            &mut missing,
            "Anims\\Short.I3D",
            0,
            &installation,
            &mut busy,
            &mut pump,
        )
        .unwrap_err();
        assert!(short.contains("short read"), "{short}");
        assert_eq!(pump.counts().empty_drains, 4);
        // Re-entry while another load runs needs the unowned deadlock clock:
        // the first timeGetTime is refused, the wait pumps once, the second
        // read ends it with I3DERR_GENERIC, and the clock refusal is what the
        // caller sees. The flag stays set and nothing is opened or loaded.
        busy = true;
        let mut waiting = AnimationSetOwner::new();
        assert_eq!(
            open_animation_set_from_installation(
                &mut waiting,
                "Anims\\Wheel.I3D",
                0,
                &installation,
                &mut busy,
                &mut pump
            ),
            Err(
                "I3D_animation_set::Open Anims\\Wheel.I3D: LoadAnimation deadlock wait (timeGetTime) is not owned"
                    .into()
            )
        );
        assert!(busy);
        assert_eq!(pump.counts().empty_drains, 5);
        assert!(waiting.data.is_none());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn animation_set_key_anim_set_id_roundtrip_and_boundaries() {
        use crate::interpolator::AnimSetId;
        assert_eq!(
            AnimationSetKey(0).to_anim_set_id(),
            Some(AnimSetId(DRIVER_ANIM_SET_TAG | 1))
        );
        assert_eq!(
            AnimationSetKey::from_anim_set_id(AnimSetId(DRIVER_ANIM_SET_TAG | 1)),
            Some(AnimationSetKey(0))
        );
        let max_valid = DRIVER_ANIM_SET_TAG - 2;
        assert_eq!(
            AnimationSetKey(max_valid).to_anim_set_id(),
            Some(AnimSetId(u32::MAX))
        );
        assert_eq!(
            AnimationSetKey::from_anim_set_id(AnimSetId(u32::MAX)),
            Some(AnimationSetKey(max_valid))
        );
        assert_eq!(
            AnimationSetKey(DRIVER_ANIM_SET_TAG - 1).to_anim_set_id(),
            None
        );
        assert_eq!(AnimationSetKey(DRIVER_ANIM_SET_TAG).to_anim_set_id(), None);
        assert_eq!(AnimationSetKey(u32::MAX).to_anim_set_id(), None);
        // Zero payload or non-tagged IDs never decode as driver keys.
        assert_eq!(AnimationSetKey::from_anim_set_id(AnimSetId(0)), None);
        assert_eq!(AnimationSetKey::from_anim_set_id(AnimSetId(1)), None);
        assert_eq!(
            AnimationSetKey::from_anim_set_id(AnimSetId(DRIVER_ANIM_SET_TAG - 1)),
            None
        );
        assert_eq!(
            AnimationSetKey::from_anim_set_id(AnimSetId(DRIVER_ANIM_SET_TAG)),
            None
        );
    }
}
