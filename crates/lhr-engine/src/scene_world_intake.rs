//! Canonical CPU world-source adapter, NOT original SceneOpen/LoadHierarchy.
//! Actual static/billboard frames/resources are staged in a real temporary model's
//! member list. Source roots link to the genuine Primary sector only after all
//! image records load, in file order; the temporary model is NEVER their parent.
//! Every frame then transfers through canonical SceneAddFrame into the actual
//! scene, followed by Primary Update and loaded-sector preparation. Source names,
//! earlier-parent links and real resources survive. Original flags6/7, loadingUI
//! callback540fd0→5bcc10, native allocation/error timing and GPU upload remain
//! outside this CPU adapter. No original MissionOpen success is implied.
//! Visual 4/6/8 retain their existing BBRD/lensflare/mirror owners; other derived world types stay gated.
#![forbid(unsafe_code)]
use super::*;
use crate::scene_file_load::LoadHierarchyReport;
use crate::scene_ownership::SceneKey;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CpuSceneWorldPhase {
    Admission,
    Input,
    Geometry,
    Resources,
    Transfer,
    Prepare,
    Complete,
}
#[derive(Debug)]
pub enum CpuSceneWorldError {
    Model(ModelError),
    DriverDomain(String),
}
#[derive(Debug)]
pub struct CpuSceneWorldProgress {
    scene: SceneKey,
    domain: crate::script_scheduler::FrameReferenceId,
    staging_model: Option<ModelKey>,
    frames: Vec<FrameKey>,
    transferred: usize,
    prepared_sectors: usize,
    phase: CpuSceneWorldPhase,
    /// `LoadMaterialu`/`LoadFramu` of the parsed file (each read as two
    /// bytes, load4ds.cpp:89,124): the entries `LoadImage` reads and reports
    /// progress over. `None` before a parse.
    source_counts: Option<(u16, u16)>,
    /// `frames` are the creator references a host stop left before their
    /// transfer (not linked to the primary sector, not on the staging
    /// model); terminal disposal releases them.
    creator_references_pending: bool,
}
impl CpuSceneWorldProgress {
    pub fn scene(&self) -> SceneKey {
        self.scene
    }
    pub fn staging_model(&self) -> Option<ModelKey> {
        self.staging_model
    }
    pub fn frames(&self) -> &[FrameKey] {
        &self.frames
    }
    pub fn transferred_frames(&self) -> usize {
        self.transferred
    }
    pub fn prepared_sectors(&self) -> usize {
        self.prepared_sectors
    }
    pub fn phase(&self) -> CpuSceneWorldPhase {
        self.phase
    }
    /// True while `frames` are untransferred creator references of a host
    /// stop inside the frame loop.
    pub fn creator_references_pending(&self) -> bool {
        self.creator_references_pending
    }
    /// The parsed file's (material, frame) entry counts, once parsed.
    pub fn source_counts(&self) -> Option<(usize, usize)> {
        self.source_counts
            .map(|(materials, frames)| (usize::from(materials), usize::from(frames)))
    }
    pub(crate) fn empty(arena: &ModelArena, scene: SceneKey) -> Self {
        Self {
            scene,
            domain: arena.lookup_reference(FrameKey(0)),
            staging_model: None,
            frames: Vec::new(),
            transferred: 0,
            prepared_sectors: 0,
            phase: CpuSceneWorldPhase::Admission,
            source_counts: None,
            creator_references_pending: false,
        }
    }
}
#[derive(Debug)]
pub struct CpuSceneWorldFailure {
    pub error: CpuSceneWorldError,
    pub progress: CpuSceneWorldProgress,
}
impl ModelArena {
    pub(crate) fn load_scene_world_cpu(
        &mut self,
        scene: SceneKey,
        installation: &lhr_assets::Installation,
        name: &str,
    ) -> Result<CpuSceneWorldProgress, CpuSceneWorldFailure> {
        self.load_scene_world_cpu_reporting(scene, installation, name, &mut |_, _| Ok(()))
    }
    /// The world intake with LoadHierarchy's progress reports: `Begin`
    /// once the host admission passed (LoadHierarchy's BEGIN follows its
    /// parameter and deadlock checks, Load.cpp:105-112; a refused admission
    /// returns before it, with no report at all), then
    /// `Step(p)` at LoadImage's `LoadProgress` points (load4ds.cpp:92/128),
    /// before each material is read (`(i/2)/LoadMaterialu`, after the parse
    /// and before any frame) and before each frame is read
    /// (`(j/2)/LoadFramu + .5`), with the raw value (the 0.02 gate and the
    /// callback are the caller's, LoadProgress LS3DF 0x60390); then `End`.
    /// On success `End` follows the frames' transfer to the scene and the
    /// root's update (`mark_loaded_model_root`, LoadHierarchy's
    /// `root->Update()`) and precedes the sector preparation, which is
    /// `I3D_scene::Open`'s `MakeReadySectors` after LoadHierarchy returns
    /// (I3d_scene.cpp:542-545). Every error raised before that point
    /// after `Begin` (a missing or corrupt file, an unsupported frame, a
    /// frame, resource or transfer failure) reports `End` first, as
    /// LoadHierarchy reports END on each of its exits. A report's `Err` is a
    /// host stop: [`ModelError::LoadCallback`], no `End`, nothing later; the
    /// frames read before a stop in the frame loop stay untransferred
    /// creator references (`creator_references_pending`) for terminal
    /// disposal. A refused `End` after an error stops the same way.
    ///
    /// The adapter parses the whole file before the material points, and
    /// realizes materials per mesh in its later resource phase instead of in
    /// LoadImage's material loop: a stop at a material point leaves no
    /// material owners, where the original would hold the materials read
    /// before it. Frame-type admission is a pre-pass before the frame
    /// points.
    pub(crate) fn load_scene_world_cpu_reporting(
        &mut self,
        scene: SceneKey,
        installation: &lhr_assets::Installation,
        name: &str,
        report: &mut dyn FnMut(&mut ModelArena, LoadHierarchyReport) -> Result<(), String>,
    ) -> Result<CpuSceneWorldProgress, CpuSceneWorldFailure> {
        let mut progress = CpuSceneWorldProgress::empty(self, scene);
        let mut begun = false;
        let mut end_reported = false;
        let result = (|| -> Result<(), ModelError> {
            let si = self.scene_index(scene)?;
            let primary = self.scenes[si].sectors[0];
            if self.scenes[si].cpu_world_intake_active
                || !self.scenes[si].frames.is_empty()
                || self.links(primary.frame())?.child.is_some()
            {
                return Err(ModelError::OriginalModelOpenUnavailable(
                    "CPU world intake requires an empty scene and no interrupted intake",
                ));
            }
            begun = true;
            report(self, LoadHierarchyReport::Begin).map_err(ModelError::LoadCallback)?;
            progress.phase = CpuSceneWorldPhase::Input;
            let path = original_static_geometry_path(name.as_bytes())?;
            let bytes = installation
                .read_original_path(&path)
                .map_err(|e| ModelError::Asset(e.to_string()))?;
            let source = if self.permissive_original_data() {
                lhr_assets::parse_four_ds_scene_billboards_permissive(&bytes)
            } else {
                lhr_assets::parse_four_ds_scene_billboards(&bytes)
            }
            .map_err(|e| ModelError::Asset(e.to_string()))?;
            let count = |len: usize| {
                u16::try_from(len)
                    .map_err(|_| ModelError::Asset("4DS entry count exceeds its u16 field".into()))
            };
            progress.source_counts = Some((
                count(source.model.materials.len())?,
                count(source.model.frames.len())?,
            ));
            let materials = source.model.materials.len();
            for index in 0..materials {
                report(
                    self,
                    LoadHierarchyReport::Step(
                        crate::scene_file_load::load_image_material_progress(index, materials),
                    ),
                )
                .map_err(ModelError::LoadCallback)?;
            }
            self.load_scene_world_parsed_cpu(
                scene,
                installation,
                Arc::new(source.model),
                &source.billboards,
                &mut progress,
                &mut |arena, entry| {
                    if entry == LoadHierarchyReport::End {
                        end_reported = true;
                    }
                    report(arena, entry)
                },
            )
        })();
        match result {
            Ok(()) => Ok(progress),
            Err(error) => {
                let error = match error {
                    ModelError::LoadCallback(_) => error,
                    error if end_reported || !begun => error,
                    error => match report(self, LoadHierarchyReport::End) {
                        Ok(()) => error,
                        Err(stop) => {
                            ModelError::LoadCallback(format!("{stop} (END after {error:?})"))
                        }
                    },
                };
                Err(CpuSceneWorldFailure {
                    error: CpuSceneWorldError::Model(error),
                    progress,
                })
            }
        }
    }
    fn load_scene_world_parsed_cpu(
        &mut self,
        scene: SceneKey,
        installation: &lhr_assets::Installation,
        source: Arc<Model>,
        billboards: &[lhr_assets::BillboardSource],
        progress: &mut CpuSceneWorldProgress,
        report: &mut dyn FnMut(&mut ModelArena, LoadHierarchyReport) -> Result<(), String>,
    ) -> Result<(), ModelError> {
        let si = self.scene_index(scene)?;
        let primary = self.scenes[si].sectors[0];
        for (index, frame) in source.frames.iter().enumerate() {
            let admitted = match (frame.kind, frame.visual) {
                (1, Some(0 | 4)) | (6, None) | (5, None) => true,
                (1, Some(5)) if self.permissive_original_data() => frame.morph.is_some(),
                (1, Some(6)) => frame.lensflare.is_some(),
                (1, Some(8)) => frame.mirror.is_some(),
                _ => false,
            };
            if !admitted {
                return Err(ModelError::UnsupportedFrame {
                    index,
                    kind: frame.kind,
                    visual: frame.visual,
                });
            }
        }
        self.scenes[si].cpu_world_intake_active = true;
        let staging = self.create_model()?;
        progress.staging_model = Some(staging);
        progress.phase = CpuSceneWorldPhase::Geometry;
        // Keep BBRD suffixes on their actual derived frames through the same
        // root-parent and staging-owner path as ordinary world geometry.
        // The existing resource loader applies them after inherited LoadImage.
        let frames = source.frames.len();
        let content = match self.load_parsed_into_model_for_root_reporting(
            staging,
            source,
            Some(primary.frame()),
            billboards,
            &mut |arena, index| {
                report(
                    arena,
                    LoadHierarchyReport::Step(crate::scene_file_load::load_image_frame_progress(
                        index, frames,
                    )),
                )
                .map_err(ModelError::LoadCallback)
            },
        ) {
            Ok(content) => content,
            Err(failure) => {
                progress.frames = failure.partial.frames;
                if matches!(failure.error, ModelError::LoadCallback(_)) {
                    // Flag the creator references first, so a failing lookup
                    // below still leaves them to terminal disposal.
                    progress.creator_references_pending = true;
                    // LoadImage constructed each frame read before the stop,
                    // visuals included; the adapter publishes their
                    // ObjectResources only in the resource phase, which never
                    // ran. Their destructor is the parsed-visual path with
                    // null resource fields.
                    for &frame in &progress.frames {
                        let fi = self.frame_index(frame)?;
                        if self.frames[fi].source.is_some()
                            && matches!(
                                self.state(frame)?.kind,
                                FrameKind::Mesh | FrameKind::Singlemesh
                            )
                        {
                            self.frames[fi].visual_admission_attempted = true;
                        }
                    }
                }
                return Err(failure.error);
            }
        };
        progress.frames = content.frames.clone();
        progress.phase = CpuSceneWorldPhase::Resources;
        self.load_plain_visual_resources(staging, installation)?;
        progress.phase = CpuSceneWorldPhase::Transfer;
        for &frame in &progress.frames {
            // Both AddFrame effects are real: retain, delete prior model owner,
            // assign Scene owner, grow/append its own actual member array.
            self.scene_add_frame(scene, frame)?;
            progress.transferred += 1;
        }
        self.release(staging.root())?;
        progress.staging_model = None;
        progress.phase = CpuSceneWorldPhase::Prepare;
        self.mark_loaded_model_root(primary.frame())?;
        // LoadHierarchy's success END (Load.cpp:202-204), before
        // I3D_scene::Open's MakeReadySectors below.
        report(self, LoadHierarchyReport::End).map_err(ModelError::LoadCallback)?;
        // Traverse actual primary child/next identities; never manufacture map
        // entries or sector registration from parsed metadata alone.
        let mut stack = Vec::new();
        if let Some(child) = self.links(primary.frame())?.child {
            stack.push(child);
        }
        let mut visited = std::collections::HashSet::new();
        while let Some(frame) = stack.pop() {
            if !visited.insert(frame.0) || visited.len() > self.frames.len() {
                return Err(ModelError::OwnershipCycle);
            }
            let links = self.links(frame)?;
            if self.state(frame)?.kind == FrameKind::Sector {
                let key = self
                    .sectors
                    .iter()
                    .find(|s| s.key.frame() == frame)
                    .ok_or(crate::frame_sector::SectorError::Buffer)?
                    .key;
                self.sector_make_ready(key)?;
                progress.prepared_sectors += 1;
            }
            if let Some(next) = links.next {
                stack.push(next);
            }
            if let Some(child) = links.child {
                stack.push(child);
            }
        }
        self.scenes[si].cpu_world_intake_active = false;
        progress.phase = CpuSceneWorldPhase::Complete;
        Ok(())
    }
    /// Explicit terminal disposal of still-staged CPU owners, NOT native
    /// exception unwinding or rollback. Already-transferred Scene members remain
    /// owned by their Scene and must close through the canonical scene owner.
    pub(crate) fn discard_scene_world_staging_cpu(
        &mut self,
        progress: &mut CpuSceneWorldProgress,
    ) -> Result<(), ModelError> {
        if progress.domain != self.lookup_reference(FrameKey(0)) {
            return Err(ModelError::ForeignArena);
        }
        let si = self.scene_index(progress.scene)?;
        self.check_owner_available(progress.scene.into())?;
        if progress.creator_references_pending {
            // The creator references of a host stop. No original path
            // releases them (LoadHierarchy would have linked, added and
            // released them in read order); they go in reverse read order,
            // children before the parents they were linked to, so no frame
            // is destroyed with live children. A host choice: read order
            // completes too, as a destroyed parent unlinks its children.
            while let Some(&frame) = progress.frames.last() {
                self.release(frame)?;
                progress.frames.pop();
            }
            progress.creator_references_pending = false;
        }
        if let Some(staging) = progress.staging_model {
            self.release(staging.root())?;
            progress.staging_model = None;
        }
        if self.scenes[si].frames.is_empty()
            && self
                .links(self.scenes[si].sectors[0].frame())?
                .child
                .is_none()
        {
            self.scenes[si].cpu_world_intake_active = false;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn failed_world_intake_retains_real_staging_owner_until_explicit_terminal_disposal() {
        let directory = std::env::temp_dir().join(format!(
            "lhr-world-failure-{}-{}",
            std::process::id(),
            crate::frame_lookup::incarnation()
        ));
        std::fs::create_dir_all(&directory).unwrap();
        let installation = lhr_assets::Installation::open(&directory).unwrap();
        let mut arena = ModelArena::default();
        let scene = arena.construct_scene_owner_prefix().unwrap();
        let mut frame = super::super::tests::frame(5, None, [0.; 3]);
        frame.sector = Some(lhr_assets::SectorRecord {
            flags: 0x801,
            group: 0,
            vertices: vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]],
            faces: vec![[0, 1, 2]],
            bounds: [[0., 0., 0.], [1., 1., 0.]],
            portals: Vec::new(),
        });
        let source = Arc::new(lhr_assets::Model {
            materials: Vec::new(),
            frames: vec![frame],
        });
        arena.sector_storage_mut().fail_on_allocation(Some(1));
        let mut progress = CpuSceneWorldProgress::empty(&arena, scene);
        let error = arena
            .load_scene_world_parsed_cpu(
                scene,
                &installation,
                source,
                &[],
                &mut progress,
                &mut |_, _| Ok(()),
            )
            .unwrap_err();
        assert_eq!(error, ModelError::NativeModelOpenResult(0x80000002));
        assert_eq!(progress.phase(), CpuSceneWorldPhase::Geometry);
        let staging = progress.staging_model().unwrap();
        assert_eq!(arena.model(staging).unwrap().frames.len(), 1);
        assert_eq!(progress.frames().len(), 1);
        assert_eq!(progress.transferred_frames(), 0);
        assert!(arena.scene(scene).unwrap().frames().is_empty());
        arena
            .discard_scene_world_staging_cpu(&mut progress)
            .unwrap();
        assert_eq!(progress.staging_model(), None);
        assert_eq!(arena.sector_storage().live_allocations(), 0);
        assert_eq!(arena.live_portal_allocations(), 0);
        assert_eq!(arena.scene_loaded_sector_count(scene).unwrap(), 0);
        assert_eq!(arena.scene_portal_count(scene).unwrap(), 0);
        let si = arena.scene_index(scene).unwrap();
        assert!(!arena.scenes[si].cpu_world_intake_active);
        for key in arena.scene(scene).unwrap().sectors {
            arena.release(key.frame()).unwrap();
        }
        arena.destroy_empty_scene_base(scene.root()).unwrap();
        assert_eq!(arena.live_frame_count(), 0);
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn lensflare_and_mirror_frames_admit_transfer_and_release_cleanly() {
        let directory = std::env::temp_dir().join(format!(
            "lhr-world-lensflare-mirror-{}-{}",
            std::process::id(),
            crate::frame_lookup::incarnation()
        ));
        std::fs::create_dir_all(&directory).unwrap();
        let installation = lhr_assets::Installation::open(&directory).unwrap();
        let mut arena = ModelArena::default();
        let scene = arena.construct_scene_owner_prefix().unwrap();

        let mut lensflare = super::super::tests::frame(1, None, [1.0, 2.0, 3.0]);
        lensflare.visual = Some(6);
        lensflare.lensflare = Some(lhr_assets::LensflareRecord {
            glows: vec![lhr_assets::LensflareGlowRecord {
                position: 0.5,
                material: 0,
            }],
        });

        let mut mirror = super::super::tests::frame(1, None, [-1.0, 0.0, 4.0]);
        mirror.visual = Some(8);
        mirror.mirror = Some(lhr_assets::MirrorRecord {
            bbox_min: [-1.0, -1.0, 0.0],
            bbox_max: [1.0, 1.0, 0.0],
            bsphere_pos: [0.0, 0.0, 0.0],
            bsphere_radius: 1.5,
            view_box: [
                1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
            ],
            color: [1.0, 1.0, 1.0],
            range: 50.0,
            vertices: vec![[-1.0, -1.0, 0.0], [1.0, -1.0, 0.0], [1.0, 1.0, 0.0]],
            faces: vec![[0, 1, 2]],
        });

        let material = lhr_assets::Material {
            flags: 1,
            ambient: [1.0; 3],
            diffuse: [1.0; 3],
            texture: String::new(),
            emission: [0.0; 3],
            opacity: 1.0,
            alpha_texture: None,
            reflection: None,
            environment_texture: None,
            animation: None,
        };
        let source = Arc::new(lhr_assets::Model {
            materials: vec![material],
            frames: vec![lensflare, mirror],
        });

        let mut progress = CpuSceneWorldProgress::empty(&arena, scene);
        arena
            .load_scene_world_parsed_cpu(
                scene,
                &installation,
                source,
                &[],
                &mut progress,
                &mut |_, _| Ok(()),
            )
            .unwrap();
        assert_eq!(progress.phase(), CpuSceneWorldPhase::Complete);
        assert_eq!(progress.staging_model(), None);
        assert_eq!(progress.transferred_frames(), 2);
        let frames = progress.frames().to_vec();
        assert_eq!(arena.scene(scene).unwrap().frames(), frames.as_slice());
        assert_eq!(arena.state(frames[0]).unwrap().kind, FrameKind::Lensflare);
        assert_eq!(
            arena
                .frame(frames[0])
                .unwrap()
                .lensflare_materials
                .as_ref()
                .map(Vec::len),
            Some(1)
        );
        assert_eq!(arena.state(frames[1]).unwrap().kind, FrameKind::Model);
        assert!(arena.frame(frames[1]).unwrap().mirror.is_some());

        for frame in frames.into_iter().rev() {
            arena.release(frame).unwrap();
        }
        assert!(arena.scene(scene).unwrap().frames().is_empty());
        for key in arena.scene(scene).unwrap().sectors {
            arena.release(key.frame()).unwrap();
        }
        arena.destroy_empty_scene_base(scene.root()).unwrap();
        assert_eq!(arena.live_frame_count(), 0);
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn lensflare_and_mirror_without_records_still_stop_before_staging() {
        let directory = std::env::temp_dir().join(format!(
            "lhr-world-missing-records-{}-{}",
            std::process::id(),
            crate::frame_lookup::incarnation()
        ));
        std::fs::create_dir_all(&directory).unwrap();
        let installation = lhr_assets::Installation::open(&directory).unwrap();
        for visual in [Some(6), Some(8)] {
            let mut arena = ModelArena::default();
            let scene = arena.construct_scene_owner_prefix().unwrap();
            let mut frame = super::super::tests::frame(1, None, [0.0; 3]);
            frame.visual = visual;
            let source = Arc::new(lhr_assets::Model {
                materials: Vec::new(),
                frames: vec![frame],
            });
            let mut progress = CpuSceneWorldProgress::empty(&arena, scene);
            let error = arena
                .load_scene_world_parsed_cpu(
                    scene,
                    &installation,
                    source,
                    &[],
                    &mut progress,
                    &mut |_, _| Ok(()),
                )
                .unwrap_err();
            assert_eq!(
                error,
                ModelError::UnsupportedFrame {
                    index: 0,
                    kind: 1,
                    visual,
                }
            );
            assert_eq!(progress.staging_model(), None);
            assert!(arena.scene(scene).unwrap().frames().is_empty());
            for key in arena.scene(scene).unwrap().sectors {
                arena.release(key.frame()).unwrap();
            }
            arena.destroy_empty_scene_base(scene.root()).unwrap();
            assert_eq!(arena.live_frame_count(), 0);
        }
        std::fs::remove_dir_all(directory).unwrap();
    }
}

#[cfg(test)]
#[path = "scene_world_billboard_tests.rs"]
mod billboard_tests;
