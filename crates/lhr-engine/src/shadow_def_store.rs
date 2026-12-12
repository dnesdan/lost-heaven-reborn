//! The production `ShadowDef` load of `I3D_shadow::Open` (PC LS3DF.dll
//! e211c85009440d6c032f2074d79184f074a9a046574648745c2594b4cef178a6, Open
//! 0x515e0): `LoadShadow` (0x60a50) and `LoadShadowImage` (0x61450) read the
//! `.6ds` through `dtaOpen`, here
//! [`lhr_assets::Installation::read_optional_original_path`] behind the
//! shared [`InstallationLoadFiles`] reader, into a [`ShadowDefBuilder`].
//!
//! `LoadShadow` shares LS3DF's `loading` flag with `LoadHierarchy` (mafia-re
//! c894500 ls3df/I3D/load/Load.cpp:264-305); the caller owns it. Unlike
//! `LoadAnimation` it pumps no messages on its normal path, only inside the
//! deadlock wait, whose clock is a refusal of the shared reader. Its `flags`
//! reach only the load callback globals, which `LoadShadowImage` never
//! reports to, so they are not read here.
//!
//! Every native failure of `LoadShadowImage` returns before it writes the
//! definition (bad name, missing file, id, version, timestamp) or is a short
//! read, which the reader refuses as a host fault, so the empty definition
//! `Open` keeps after a failed load is exact.
#![forbid(unsafe_code)]

use crate::animation_set_store::InstallationLoadFiles;
use crate::frame_shadow::{
    ShadowDefBackend, ShadowDefBuilder, ShadowDefData, ShadowLoadError, ShadowVisualBackend,
    UnownedShadowTextures,
};
use crate::frame_transform::FrameKey;
use crate::host_message_pump::HostMessagePump;
use crate::model_loading::ModelArena;
use crate::scene_file_load::{load_shadow, load_shadow_image, LoadStatus};

/// [`ShadowDefBackend`] over the installation. A host fault (an unreadable
/// archive, a short read, an unowned loader dependency, a failed
/// reservation) is kept for [`InstallationShadowDefs::take_host_error`] and
/// never stands in for an HRESULT.
pub(crate) struct InstallationShadowDefs<'a, 'b> {
    files: InstallationLoadFiles<'a>,
    loading: &'b mut bool,
}

impl<'a, 'b> InstallationShadowDefs<'a, 'b> {
    pub(crate) fn new(
        installation: &'a lhr_assets::Installation,
        pump: &'a mut HostMessagePump,
        loading: &'b mut bool,
    ) -> Self {
        Self {
            files: InstallationLoadFiles::new(installation, pump, "LoadShadow", "LoadShadowImage"),
            loading,
        }
    }

    pub(crate) fn take_host_error(&mut self) -> Option<String> {
        self.files.take_host_error()
    }
}

impl ShadowDefBackend for InstallationShadowDefs<'_, '_> {
    fn load_shadow_def(
        &mut self,
        name: &[u8],
        _flags: u32,
    ) -> Result<ShadowDefData, ShadowLoadError> {
        let Ok(name) = std::str::from_utf8(name) else {
            self.files
                .refuse("LoadShadow file name outside the ASCII admission".into());
            return Err(ShadowLoadError::Failed(LoadStatus::InvalidParams.as_u32()));
        };
        let mut builder = ShadowDefBuilder::default();
        // `Open` allocated the definition before the call: `def` is present.
        let status = load_shadow(
            &mut self.files,
            self.loading,
            name,
            true,
            &mut |files, file| load_shadow_image(files, &mut builder, file, None),
        );
        if status != LoadStatus::Ok {
            return Err(ShadowLoadError::Failed(status.as_u32()));
        }
        builder.finish().ok_or_else(|| {
            self.files.refuse(format!(
                "LoadShadowImage {name}: ShadowDef reservation failed (native fatal OUTOFMEM)"
            ));
            ShadowLoadError::Failed(LoadStatus::OutOfMem.as_u32())
        })
    }
}

/// `shadow->Open(name, flags, NULL, NULL)` (LS3DF 0x515e0) over the
/// installation: the native result word, or `Err` for a host fault. The
/// shadow's visual is `visuals`' record; it has no texture to release.
#[allow(clippy::too_many_arguments)]
pub(crate) fn open_shadow_from_installation(
    arena: &mut ModelArena,
    shadow: FrameKey,
    name: &[u8],
    flags: u32,
    installation: &lhr_assets::Installation,
    loading: &mut bool,
    pump: &mut HostMessagePump,
    visuals: &mut impl ShadowVisualBackend,
) -> Result<u32, String> {
    let mut defs = InstallationShadowDefs::new(installation, pump, loading);
    let result = arena.shadow_open(
        shadow,
        name,
        flags,
        &mut UnownedShadowTextures,
        &mut defs,
        visuals,
    );
    let label = String::from_utf8_lossy(name);
    if let Some(error) = defs.take_host_error() {
        return Err(format!("I3D_shadow::Open {label}: {error}"));
    }
    result.map_err(|error| format!("I3D_shadow::Open {label}: {error:?}"))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::frame_shadow::ShadowVisualHeap;
    use crate::host_message_pump::HostMessagePumpMode;

    /// A loose-file installation in a fresh temporary root, removed on drop.
    struct TempInstallation {
        root: std::path::PathBuf,
        installation: lhr_assets::Installation,
    }

    impl Drop for TempInstallation {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    fn installation_with(files: &[(&str, &[u8])]) -> TempInstallation {
        use std::sync::atomic::{AtomicU32, Ordering};
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let root = std::env::temp_dir().join(format!(
            "lhr-shadow-def-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&root).unwrap();
        for (path, bytes) in files {
            let full = root.join(path);
            std::fs::create_dir_all(full.parent().unwrap()).unwrap();
            std::fs::write(full, bytes).unwrap();
        }
        let installation = lhr_assets::Installation::open(&root).unwrap();
        TempInstallation { root, installation }
    }

    fn open(
        files: &TempInstallation,
        name: &[u8],
        loading: &mut bool,
    ) -> (ModelArena, FrameKey, Result<u32, String>, u32) {
        let mut pump = HostMessagePump::default();
        pump.select(HostMessagePumpMode::NoWindow).unwrap();
        let mut arena = ModelArena::default();
        let mut visuals = ShadowVisualHeap::default();
        let shadow = arena.create_shadow_frame(&mut visuals).unwrap();
        let result = open_shadow_from_installation(
            &mut arena,
            shadow,
            name,
            0,
            &files.installation,
            loading,
            &mut pump,
            &mut visuals,
        );
        (arena, shadow, result, pump.counts().empty_drains)
    }

    fn assert_empty_def(arena: &ModelArena, shadow: FrameKey) {
        let def = arena.shadow_def_of(shadow).unwrap().unwrap();
        assert!(def.verts.is_empty() && def.faces.is_empty() && def.parts.is_empty());
    }

    /// A version-2 `.6ds`: two verts, three face indices, one part whose
    /// stored name carries a NUL before its length ends.
    pub(crate) fn six_ds() -> Vec<u8> {
        let mut file = b"6DS\0".to_vec();
        file.extend_from_slice(&2u16.to_le_bytes());
        // A non-zero FILETIME: LoadShadow passes no time, so it is not read.
        file.extend_from_slice(&0x01c2_2763_dba4_0400u64.to_le_bytes());
        // ShadowInfo: three u16 counts.
        for count in [2u16, 3, 1] {
            file.extend_from_slice(&count.to_le_bytes());
        }
        for value in [1.0f32, 2.0, 3.0, 4.0, 5.0, 6.0] {
            file.extend_from_slice(&value.to_le_bytes());
        }
        for face in [0u16, 1, 0] {
            file.extend_from_slice(&face.to_le_bytes());
        }
        file.extend_from_slice(&2u32.to_le_bytes());
        file.extend_from_slice(&1u32.to_le_bytes());
        file.push(6);
        file.extend_from_slice(b"door\0x");
        file
    }

    #[test]
    fn open_loads_the_6ds_into_the_shadow_definition() {
        let files = installation_with(&[("models/ShadowMan.6ds", &six_ds())]);
        let mut loading = false;
        let (arena, shadow, result, pumps) = open(&files, b"models\\ShadowMan.i3d", &mut loading);
        assert_eq!(result, Ok(0));
        // LoadShadow's normal path pumps no messages.
        assert_eq!(pumps, 0);
        assert!(!loading);
        let def = arena.shadow_def_of(shadow).unwrap().unwrap();
        assert_eq!(def.verts, vec![[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]]);
        assert_eq!(def.faces, vec![0, 1, 0]);
        assert_eq!(def.parts.len(), 1);
        // The C string ends at its first NUL, as FindParts' strcmp reads it.
        assert_eq!(def.parts[0].name, b"door");
        assert_eq!((def.parts[0].num_verts, def.parts[0].num_faces), (2, 1));
    }

    #[test]
    fn a_missing_file_keeps_an_empty_definition_and_reports_nofile() {
        let files = installation_with(&[]);
        let mut loading = false;
        let (arena, shadow, result, _) = open(&files, b"models\\alfaS.i3d", &mut loading);
        assert_eq!(result, Ok(LoadStatus::NoFile.as_u32()));
        assert_empty_def(&arena, shadow);
    }

    #[test]
    fn a_short_file_with_a_bad_id_is_corrupted_not_a_host_fault() {
        // Only the 4-byte id is read before its check.
        let files = installation_with(&[("models/x.6ds", b"7DS\0\x02\0")]);
        let mut loading = false;
        let (arena, shadow, result, _) = open(&files, b"models\\x.i3d", &mut loading);
        assert_eq!(result, Ok(LoadStatus::FileCorrupted.as_u32()));
        assert!(!loading);
        assert_empty_def(&arena, shadow);
    }

    #[test]
    fn a_short_file_with_a_bad_version_reports_badversion() {
        // The version is checked before the 8-byte timestamp is read.
        let files = installation_with(&[("models/x.6ds", b"6DS\0\x03\0\x01\x02")]);
        let mut loading = false;
        let (arena, shadow, result, _) = open(&files, b"models\\x.i3d", &mut loading);
        assert_eq!(result, Ok(LoadStatus::BadVersion.as_u32()));
        assert_empty_def(&arena, shadow);
    }

    #[test]
    fn a_short_read_is_a_host_fault_not_an_hresult() {
        let mut file = six_ds();
        file.truncate(file.len() - 3);
        let files = installation_with(&[("models/x.6ds", &file)]);
        let mut loading = false;
        let (_, _, result, _) = open(&files, b"models\\x.i3d", &mut loading);
        let error = result.unwrap_err();
        assert!(
            error.contains("short read") && error.contains("native LoadShadowImage"),
            "{error}"
        );
        assert!(!loading);
    }

    #[test]
    fn a_held_loading_flag_reaches_the_unowned_deadlock_clock() {
        let files = installation_with(&[("models/x.6ds", &six_ds())]);
        let mut loading = true;
        let (arena, shadow, result, pumps) = open(&files, b"models\\x.i3d", &mut loading);
        let error = result.unwrap_err();
        assert!(
            error.contains("LoadShadow deadlock wait (timeGetTime) is not owned"),
            "{error}"
        );
        // The deadlock wait pumped once; its return leaves the flag to its
        // holder and loads nothing.
        assert_eq!(pumps, 1);
        assert!(loading);
        assert_empty_def(&arena, shadow);
    }
}
