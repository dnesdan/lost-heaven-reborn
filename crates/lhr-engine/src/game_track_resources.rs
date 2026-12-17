//! `InitStep::TrackResources` (`C_game::Init` `intern_load` block, `game.cpp:637-939`) and
//! `C_game::DoneIntern` (`GAME 0x5a4d20`, `game.cpp:1448-1592`) zero-leak teardown.
//!
//! Game.exe SHA-256 `08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27`,
//! base `0x400000`, `mafia-re` `game/mission/game.{h,cpp}`, `actors/C_smoke_trail.{h,cpp}`
//! (`Init` `0x430830`, `GameInit` `0x4aa3a0`, `GameDone` `0x4aa400`), `actors/C_cartridge.{h,cpp}`
//! (`Init` `0x430830`, `GameInit` `0x430a70`, `SetShotgunShell` `0x430b50`).
#![forbid(unsafe_code)]

/// Number of decal textures loaded into `C_game::track_textures` (`game.h:538`).
pub const NUM_TRACK_TEXTURES: usize = 10;
/// `TRACK_TEXTURE_BFOOTPRINT` index (`game.h:129`): `"2bfootprint.bmp"`.
pub const TRACK_TEXTURE_BFOOTPRINT: usize = 6;
/// `TRACK_TEXTURE_PAW` index (`game.h:131`): `"2dogfoot.bmp"`.
pub const TRACK_TEXTURE_PAW: usize = 8;
/// `TRACK_TEXTURE_SCRATCH` index (`game.h:133`): `"skrob.tga"`.
pub const TRACK_TEXTURE_SCRATCH: usize = 9;

/// `ITC_ALPHA` (`IGraph.h:642`): image's own alpha channel.
pub const ITC_ALPHA: u32 = 0x2;
/// `ITC_USE_ALPHA` (`IGraph.h:643`): separate alpha image filename.
pub const ITC_USE_ALPHA: u32 = 0x4;

/// `MAX_TRACK_PROJECTORS` (`game.h:536`).
pub const MAX_TRACK_PROJECTORS: usize = 100;
/// `MAX_SCRATCHES` (`game.h:654`).
pub const MAX_SCRATCHES: usize = 100;
/// `PROJECTOR_MODE_BLEND` (`I3d_projector.h:14`).
pub const PROJECTOR_MODE_BLEND: u32 = 1;

/// `MAX_SMOKE_TRAILS` (`game.h:520`).
pub const MAX_SMOKE_TRAILS: usize = 32;
/// `MAX_CARTRIDGES` (`game.h:523`).
pub const MAX_CARTRIDGES: usize = 100;
/// `MAX_SHOTGUN_SHELLS` (`game.h:526`).
pub const MAX_SHOTGUN_SHELLS: usize = 30;

/// Number of bullet-hole prototype models (`hole1.i3d`..`hole3.i3d`, `game.cpp:98`).
pub const NUM_HOLE_MODELS: usize = 3;
/// `MAX_HOLES` (`game.h:529`).
pub const MAX_HOLES: usize = 100;

/// `CARTRIDGE_SOUNDS` (`C_cartridge.h:6`).
pub const CARTRIDGE_SOUNDS: usize = 3;
/// `NUM_SHOOT_SOUNDS` (`game.h:549`).
pub const NUM_SHOOT_SOUNDS: usize = 10;
/// `NUM_SHOOT_LIGHTS` (`game.h:551`).
pub const NUM_SHOOT_LIGHTS: usize = 10;
/// `NUM_DELAYED_SOUNDS` (`game.h:553`).
pub const NUM_DELAYED_SOUNDS: usize = 3;
/// `SOUND_SHOT_WHIZZ` (`game.cpp:67`).
pub const SOUND_SHOT_WHIZZ: u32 = 0xbf;

/// `I3DLIGHT_POINT` (`I3d_light.h:9`).
pub const I3DLIGHT_POINT: u32 = 1;
/// `I3DLIGHTMODE_VERTEX` (`I3d_light.h:22`).
pub const I3DLIGHTMODE_VERTEX: u32 = 0x1;
/// `I3DLIGHTMODE_DYNAMIC_LM` (`I3d_light.h:25`).
pub const I3DLIGHTMODE_DYNAMIC_LM: u32 = 0x10;
/// Light mode flags passed to each `shoot_lights[i]` (`game.cpp:890`).
pub const SHOOT_LIGHT_MODE: u32 = I3DLIGHTMODE_VERTEX | I3DLIGHTMODE_DYNAMIC_LM;

/// Model filename for smoke trails (`game.cpp:738`, VA `0x6371dc`).
pub const SMOKE_TRAIL_MODEL: &str = "2stone.i3d";
/// Model filename for brass cartridge cases (`game.cpp:776`, VA `0x6371cc`).
pub const CARTRIDGE_MODEL: &str = "2nabojnice.i3d";
/// Model filename for shotgun shells (`game.cpp:810`, VA `0x6371b4`).
pub const SHOTGUN_SHELL_MODEL: &str = "2nabojniceb.i3d";
/// Child frame lookup name for cartridges and shotgun shells (`game.cpp:779,812`, VA `0x6371c4`).
pub const CARTRIDGE_CHILD_NAME: &str = "Line01";
/// Child frame lookup name for hole models (`game.cpp:846`, VA `0x6371a8`).
pub const HOLE_CHILD_NAME: &str = "Rectangle01";
/// Assigned visual name for hole prototypes and instances (`game.cpp:854,869`, VA `0x63719c`).
pub const HOLE_OBJECT_NAME: &str = "dUra_fiRe";
/// Bullet-hole prototype model filenames (`game.cpp:98-105`, VAs `0x63715c`/`0x637150`/`0x637144`).
pub const HOLE_MODEL_NAMES: [&str; NUM_HOLE_MODELS] = ["hole1.i3d", "hole2.i3d", "hole3.i3d"];
/// Sheet model filename (`game.cpp:913`, VA `0x636164`).
pub const SHEET_MODEL: &str = "9sheet.i3d";
/// Money model filename (`game.cpp:928`, VA `0x636158`).
pub const MONEY_MODEL: &str = "9money.i3d";

/// Loading progress marks emitted across `InitStep::TrackResources` (`game.cpp:696,727,765,835,873`).
pub const PROGRESS_TEXTURES: f32 = 0.75;
pub const PROGRESS_PROJECTORS: f32 = 0.78;
pub const PROGRESS_SMOKE_TRAILS: f32 = 0.80;
pub const PROGRESS_CARTRIDGES: f32 = 0.83;
pub const PROGRESS_HOLES: f32 = 0.86;

/// Opaque handle to a host-created `ITexture`.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct TrackTextureHandle(pub u32);
/// Opaque handle to a host-created `I3D_frame` / `I3D_projector` / `I3D_model` / `I3D_object`.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct TrackFrameHandle(pub u32);
/// Opaque handle to a host-created `I3D_sound`.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct TrackSoundHandle(pub u32);
/// Opaque handle to a host-created `I3D_light`.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct TrackLightHandle(pub u32);

/// Descriptor of one entry in `C_game::track_textures[10]` (`game.cpp:640-694`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TrackTextureSpec {
    pub index: usize,
    pub diffuse: &'static str,
    pub alpha: Option<&'static str>,
    pub flags: u32,
}

/// Exact 10 decal textures verified against `mafia-re/game/mission/game.cpp:640-694` and
/// `Game.exe` string literals (`0x6371e8`–`0x6372c4`).
pub const TRACK_TEXTURE_SPECS: [TrackTextureSpec; NUM_TRACK_TEXTURES] = [
    TrackTextureSpec {
        index: 0,
        diffuse: "2blood.bmp",
        alpha: Some("2blood+.bmp"),
        flags: ITC_USE_ALPHA,
    },
    TrackTextureSpec {
        index: 1,
        diffuse: "2flek.bmp",
        alpha: Some("2flek+.bmp"),
        flags: ITC_USE_ALPHA,
    },
    TrackTextureSpec {
        index: 2,
        diffuse: "2dirbet.bmp",
        alpha: Some("2dirbet+.bmp"),
        flags: ITC_USE_ALPHA,
    },
    TrackTextureSpec {
        index: 3,
        diffuse: "2dirdre.bmp",
        alpha: Some("2dirdre+.bmp"),
        flags: ITC_USE_ALPHA,
    },
    TrackTextureSpec {
        index: 4,
        diffuse: "2dirple.bmp",
        alpha: Some("2dirple+.bmp"),
        flags: ITC_USE_ALPHA,
    },
    TrackTextureSpec {
        index: 5,
        diffuse: "2dirsklo.bmp",
        alpha: Some("2dirsklo.bmp"),
        flags: ITC_USE_ALPHA,
    },
    TrackTextureSpec {
        index: TRACK_TEXTURE_BFOOTPRINT,
        diffuse: "2bfootprint.bmp",
        alpha: Some("2bfootprint+.bmp"),
        flags: ITC_USE_ALPHA,
    },
    TrackTextureSpec {
        index: 7,
        diffuse: "2blood3.bmp",
        alpha: Some("2blood3+.bmp"),
        flags: ITC_USE_ALPHA,
    },
    TrackTextureSpec {
        index: TRACK_TEXTURE_PAW,
        diffuse: "2dogfoot.bmp",
        alpha: Some("2dogfoot+.bmp"),
        flags: ITC_USE_ALPHA,
    },
    TrackTextureSpec {
        index: TRACK_TEXTURE_SCRATCH,
        diffuse: "skrob.tga",
        alpha: None,
        flags: ITC_ALPHA,
    },
];

/// `C_game::S_track_projector` (`game.h:375-387`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TrackProjectorSlot {
    pub frame: Option<TrackFrameHandle>,
    pub in_collision: bool,
    pub growing: bool,
    pub scale: f32,
    pub hit_frame: Option<TrackFrameHandle>,
}

/// `C_game::S_scratch` (`game.h:404-411`).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ScratchSlot {
    pub frame: Option<TrackFrameHandle>,
    pub car_id: Option<u32>,
    pub car_frame: Option<TrackFrameHandle>,
    pub hits: i32,
}

/// `C_smoke_trail` initialized state (`0x4aa2b0` ctor + `0x430830` Init + `0x4aa3a0` GameInit).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SmokeTrailSlot {
    pub frame: TrackFrameHandle,
    pub axis: [f32; 3],
    pub set_states: bool,
    pub radius: f32,
    pub not_saved: bool,
    pub use_coll: bool,
    pub on: bool,
}

impl SmokeTrailSlot {
    /// Exact field setup of `new C_smoke_trail` + `Init(obj)` (`0x430830`) + `obj->SetOn(false)`
    /// + `GameInit()` (`0x4aa3a0`).
    pub const fn init_and_game_init(frame: TrackFrameHandle) -> Self {
        Self {
            frame,
            axis: [0.0, 1.0, 0.0],
            set_states: false,
            radius: 0.1,
            not_saved: true,
            use_coll: false,
            on: false,
        }
    }
}

/// `C_cartridge` initialized state (`0x4307d0` ctor + `0x430830` Init + `0x430a70` GameInit).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CartridgeSlot {
    pub frame: TrackFrameHandle,
    pub axis: [f32; 3],
    pub set_states: bool,
    pub radius: f32,
    pub level_only: bool,
    pub not_saved: bool,
    pub use_coll: bool,
    pub shotgun_shell: bool,
    pub bounce: f32,
}

impl CartridgeSlot {
    /// Exact field setup of `new C_cartridge` + `Init(obj)` (`0x430830`) + `GameInit()` (`0x430a70`).
    pub const fn init_and_game_init(frame: TrackFrameHandle) -> Self {
        Self {
            frame,
            axis: [0.0, 1.0, 0.0],
            set_states: false,
            radius: 0.1,
            level_only: true,
            not_saved: true,
            use_coll: false,
            shotgun_shell: false,
            bounce: 0.5,
        }
    }

    /// `C_cartridge::SetShotgunShell(bool on)` (`GAME 0x430b50`, `C_cartridge.cpp:113-118`).
    pub fn set_shotgun_shell(&mut self, on: bool) {
        self.shotgun_shell = on;
        if on {
            self.bounce = 0.2;
        }
    }
}

/// `C_game::S_shoot_light` (`game.h:389-395`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ShootLightSlot {
    pub light: Option<TrackLightHandle>,
    pub time: i32,
    pub flags: u16,
}

impl Default for ShootLightSlot {
    fn default() -> Self {
        Self {
            light: None,
            time: -1,
            flags: 0,
        }
    }
}

/// `C_game::S_delayed_sound` (`game.h:397-401`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DelayedSoundSlot {
    pub sound: Option<TrackSoundHandle>,
    pub time: i32,
}

impl Default for DelayedSoundSlot {
    fn default() -> Self {
        Self {
            sound: None,
            time: -1,
        }
    }
}

/// Host resource factory and lifecycle boundary for [`TrackResourcesOwner`].
pub trait TrackResourcesHost {
    type Error;

    fn show_progress(&mut self, progress: f32) -> Result<(), Self::Error>;

    fn create_texture(
        &mut self,
        spec: TrackTextureSpec,
    ) -> Result<Option<TrackTextureHandle>, Self::Error>;
    fn release_texture(&mut self, texture: TrackTextureHandle);

    fn create_projector(
        &mut self,
        mode: u32,
        orthogonal: bool,
        on: bool,
    ) -> Result<Option<TrackFrameHandle>, Self::Error>;
    fn erase_projector_collision(&mut self, projector_index: usize);

    fn open_model(&mut self, filename: &str) -> Result<Option<TrackFrameHandle>, Self::Error>;
    fn model_first_visual_child(&self, model: TrackFrameHandle) -> Option<TrackFrameHandle>;
    fn find_child_frame(
        &self,
        model: TrackFrameHandle,
        child_name: &str,
    ) -> Option<TrackFrameHandle>;
    fn create_visual_object_duplicate(
        &mut self,
        source: TrackFrameHandle,
    ) -> Result<Option<TrackFrameHandle>, Self::Error>;
    fn create_visual_object(&mut self) -> Result<Option<TrackFrameHandle>, Self::Error>;

    fn set_frame_name(&mut self, frame: TrackFrameHandle, name: &str);
    fn set_frame_on(&mut self, frame: TrackFrameHandle, on: bool);
    fn unlink_frame(&mut self, frame: TrackFrameHandle);
    fn debustize_and_no_shadow(&mut self, frame: TrackFrameHandle);
    fn release_frame(&mut self, frame: TrackFrameHandle);

    fn create_sound(&mut self) -> Result<Option<TrackSoundHandle>, Self::Error>;
    fn construct_sound(&mut self, sound: TrackSoundHandle, sound_id: u32, looping: bool, on: bool);
    fn set_sound_on(&mut self, sound: TrackSoundHandle, on: bool);
    fn release_sound(&mut self, sound: TrackSoundHandle);

    fn create_shoot_light(
        &mut self,
        light_type: u32,
        diffuse: [f32; 3],
        diffuse_power: f32,
        mode: u32,
        on: bool,
    ) -> Result<Option<TrackLightHandle>, Self::Error>;
    fn unlink_and_turn_off_light(&mut self, light: TrackLightHandle);
    fn release_light(&mut self, light: TrackLightHandle);
}

/// Owned resource tables populated by `InitStep::TrackResources` (`game.cpp:637-939`)
/// and torn down by `C_game::Done` / `C_game::DoneIntern` (`game.cpp:1303-1592`).
#[derive(Clone, Debug, PartialEq)]
pub struct TrackResourcesOwner {
    pub intern_loaded: bool,
    pub track_textures: [Option<TrackTextureHandle>; NUM_TRACK_TEXTURES],
    pub track_projectors: Vec<TrackProjectorSlot>,
    pub track_projector_next: i32,
    pub growing_projectors: i32,
    pub scratches: Vec<ScratchSlot>,
    pub smoke_trails: [Option<SmokeTrailSlot>; MAX_SMOKE_TRAILS],
    pub num_smoke_trails: i32,
    pub cartridges: Vec<Option<CartridgeSlot>>,
    pub num_cartridges: i32,
    pub shotgun_shells: [Option<CartridgeSlot>; MAX_SHOTGUN_SHELLS],
    pub num_shotgun_shells: i32,
    pub hole_models: Vec<TrackFrameHandle>,
    pub holes: Vec<Option<TrackFrameHandle>>,
    pub num_holes: i32,
    pub cartridge_sounds: [Option<TrackSoundHandle>; CARTRIDGE_SOUNDS],
    pub shoot_sounds: [Option<TrackSoundHandle>; NUM_SHOOT_SOUNDS],
    pub shoot_lights: [ShootLightSlot; NUM_SHOOT_LIGHTS],
    pub delayed_sounds: [DelayedSoundSlot; NUM_DELAYED_SOUNDS],
    pub sheet: Option<TrackFrameHandle>,
    pub unknown_365c: Option<TrackFrameHandle>,
    pub money: Option<TrackFrameHandle>,
}

impl Default for TrackResourcesOwner {
    fn default() -> Self {
        Self::new()
    }
}

impl TrackResourcesOwner {
    pub fn new() -> Self {
        Self {
            intern_loaded: false,
            track_textures: [None; NUM_TRACK_TEXTURES],
            track_projectors: vec![TrackProjectorSlot::default(); MAX_TRACK_PROJECTORS],
            track_projector_next: 0,
            growing_projectors: 0,
            scratches: vec![ScratchSlot::default(); MAX_SCRATCHES],
            smoke_trails: [None; MAX_SMOKE_TRAILS],
            num_smoke_trails: 0,
            cartridges: vec![None; MAX_CARTRIDGES],
            num_cartridges: 0,
            shotgun_shells: [None; MAX_SHOTGUN_SHELLS],
            num_shotgun_shells: 0,
            hole_models: Vec::new(),
            holes: vec![None; MAX_HOLES],
            num_holes: 0,
            cartridge_sounds: [None; CARTRIDGE_SOUNDS],
            shoot_sounds: [None; NUM_SHOOT_SOUNDS],
            shoot_lights: [ShootLightSlot::default(); NUM_SHOOT_LIGHTS],
            delayed_sounds: [DelayedSoundSlot::default(); NUM_DELAYED_SOUNDS],
            sheet: None,
            unknown_365c: None,
            money: None,
        }
    }

    /// Execute `InitStep::TrackResources` (`game.cpp:637-939`) in native order.
    ///
    /// Note that `_show_progress_(0.75f)` always fires even when `intern_load == false`
    /// (`game.cpp:696`), whereas the `0.78/0.80/0.83/0.86` marks live inside `if (intern_load)`.
    pub fn intern_load<H: TrackResourcesHost + ?Sized>(
        &mut self,
        host: &mut H,
        intern_load: bool,
        anim_preload: bool,
    ) -> Result<(), H::Error> {
        if intern_load {
            for spec in TRACK_TEXTURE_SPECS {
                self.track_textures[spec.index] = host.create_texture(spec)?;
            }
        }
        host.show_progress(PROGRESS_TEXTURES)?;

        if !intern_load {
            return Ok(());
        }

        self.track_projector_next = 0;
        for i in (0..MAX_TRACK_PROJECTORS).rev() {
            let slot = &mut self.track_projectors[i];
            slot.in_collision = false;
            slot.frame = host.create_projector(PROJECTOR_MODE_BLEND, true, false)?;
        }
        for i in (0..MAX_SCRATCHES).rev() {
            let slot = &mut self.scratches[i];
            slot.car_id = None;
            slot.car_frame = None;
            slot.frame = host.create_projector(PROJECTOR_MODE_BLEND, true, false)?;
        }
        host.show_progress(PROGRESS_PROJECTORS)?;

        // Smoke trails (`2stone.i3d`, `game.cpp:730-764`).
        self.num_smoke_trails = 0;
        self.smoke_trails = [None; MAX_SMOKE_TRAILS];
        if anim_preload {
            if let Some(model) = host.open_model(SMOKE_TRAIL_MODEL)? {
                let outcome = (|| -> Result<(), H::Error> {
                    if let Some(vis) = host.model_first_visual_child(model) {
                        for slot in &mut self.smoke_trails {
                            if let Some(obj) = host.create_visual_object_duplicate(vis)? {
                                host.set_frame_on(obj, false);
                                *slot = Some(SmokeTrailSlot::init_and_game_init(obj));
                            }
                        }
                    }
                    Ok(())
                })();
                host.release_frame(model);
                outcome?;
            }
        }
        host.show_progress(PROGRESS_SMOKE_TRAILS)?;

        // Cartridges (`2nabojnice.i3d` -> `Line01`, `game.cpp:768-801`).
        self.num_cartridges = 0;
        self.cartridges.fill(None);
        if anim_preload {
            if let Some(model) = host.open_model(CARTRIDGE_MODEL)? {
                let outcome = (|| -> Result<(), H::Error> {
                    if let Some(line) = host.find_child_frame(model, CARTRIDGE_CHILD_NAME) {
                        for slot in &mut self.cartridges {
                            if let Some(obj) = host.create_visual_object_duplicate(line)? {
                                *slot = Some(CartridgeSlot::init_and_game_init(obj));
                            }
                        }
                    }
                    Ok(())
                })();
                host.release_frame(model);
                outcome?;
            }
        }

        // Shotgun shells (`2nabojniceb.i3d` -> `Line01`, `game.cpp:802-834`).
        self.num_shotgun_shells = 0;
        self.shotgun_shells = [None; MAX_SHOTGUN_SHELLS];
        if anim_preload {
            if let Some(model) = host.open_model(SHOTGUN_SHELL_MODEL)? {
                let outcome = (|| -> Result<(), H::Error> {
                    if let Some(line) = host.find_child_frame(model, CARTRIDGE_CHILD_NAME) {
                        for slot in &mut self.shotgun_shells {
                            if let Some(obj) = host.create_visual_object_duplicate(line)? {
                                *slot = Some(CartridgeSlot::init_and_game_init(obj));
                            }
                        }
                    }
                    Ok(())
                })();
                host.release_frame(model);
                outcome?;
            }
        }
        host.show_progress(PROGRESS_CARTRIDGES)?;

        // Bullet hole prototypes (`hole1..3.i3d` -> `Rectangle01` -> `"dUra_fiRe"`, `game.cpp:838-861`).
        self.hole_models.clear();
        for model_name in HOLE_MODEL_NAMES {
            if let Some(model) = host.open_model(model_name)? {
                let outcome = (|| -> Result<(), H::Error> {
                    if let Some(rect) = host.find_child_frame(model, HOLE_CHILD_NAME) {
                        if let Some(obj) = host.create_visual_object_duplicate(rect)? {
                            host.set_frame_name(obj, HOLE_OBJECT_NAME);
                            host.unlink_frame(obj);
                            self.hole_models.push(obj);
                        }
                    }
                    Ok(())
                })();
                host.release_frame(model);
                outcome?;
            }
        }

        // Bullet hole visual pool (`MAX_HOLES`, `game.cpp:862-872`).
        self.num_holes = 0;
        self.holes.fill(None);
        for slot in &mut self.holes {
            if let Some(obj) = host.create_visual_object()? {
                host.set_frame_name(obj, HOLE_OBJECT_NAME);
                host.unlink_frame(obj);
                *slot = Some(obj);
            }
        }
        host.show_progress(PROGRESS_HOLES)?;

        // Sounds and shoot lights (`game.cpp:876-905`).
        for slot in &mut self.cartridge_sounds {
            *slot = host.create_sound()?;
        }
        for slot in &mut self.shoot_sounds {
            *slot = host.create_sound()?;
        }
        for slot in &mut self.shoot_lights {
            slot.time = -1;
            slot.light = host.create_shoot_light(
                I3DLIGHT_POINT,
                [1.0, 1.0, 1.0],
                1.0,
                SHOOT_LIGHT_MODE,
                false,
            )?;
        }
        for slot in &mut self.delayed_sounds {
            slot.time = -1;
            slot.sound = host.create_sound()?;
            if let Some(sound) = slot.sound {
                host.construct_sound(sound, SOUND_SHOT_WHIZZ, false, false);
            }
        }

        // Sheet (`9sheet.i3d`) and money (`9money.i3d`) (`game.cpp:908-938`).
        self.unknown_365c = None;
        self.sheet = host.open_model(SHEET_MODEL)?;
        if let Some(sheet) = self.sheet {
            host.debustize_and_no_shadow(sheet);
        }
        self.money = host.open_model(MONEY_MODEL)?;
        if let Some(money) = self.money {
            host.debustize_and_no_shadow(money);
        }

        self.intern_loaded = true;
        Ok(())
    }

    /// `C_game::Done` unlink / turn-off pass (`game.cpp:1303-1353, 1429-1434`), keeping
    /// persistent `intern_loaded` allocations alive across mission retries.
    pub fn done_unlink<H: TrackResourcesHost + ?Sized>(&mut self, host: &mut H) {
        for i in (0..self.track_projectors.len()).rev() {
            let p = &mut self.track_projectors[i];
            if p.in_collision {
                host.erase_projector_collision(i);
                p.in_collision = false;
            }
            if let Some(frame) = p.frame {
                host.unlink_frame(frame);
            }
        }
        for i in (0..self.scratches.len()).rev() {
            if let Some(frame) = self.scratches[i].frame {
                host.unlink_frame(frame);
            }
        }
        for slot in self.cartridges.iter().flatten() {
            host.unlink_frame(slot.frame);
        }
        for slot in self.shotgun_shells.iter().flatten() {
            host.unlink_frame(slot.frame);
        }
        for frame in self.holes.iter().flatten() {
            host.unlink_frame(*frame);
        }
        for sound in self.cartridge_sounds.iter().flatten() {
            host.set_sound_on(*sound, false);
        }
        for sound in self.shoot_sounds.iter().flatten() {
            host.set_sound_on(*sound, false);
        }
        for slot in &self.shoot_lights {
            if let Some(light) = slot.light {
                host.unlink_and_turn_off_light(light);
            }
        }
        for slot in &self.delayed_sounds {
            if let Some(sound) = slot.sound {
                host.set_sound_on(sound, false);
            }
        }
        if let Some(sheet) = self.sheet {
            host.unlink_frame(sheet);
        }
        if let Some(extra) = self.unknown_365c {
            host.unlink_frame(extra);
        }
        if let Some(money) = self.money {
            host.unlink_frame(money);
        }
    }

    /// `C_game::DoneIntern` (`GAME 0x5a4d20`, `game.cpp:1448-1592`) full zero-leak teardown.
    /// Returns `false` if `!self.intern_loaded` (idempotent guard).
    pub fn done_intern_release<H: TrackResourcesHost + ?Sized>(&mut self, host: &mut H) -> bool {
        if !self.intern_loaded {
            return false;
        }
        self.intern_loaded = false;

        for i in (0..NUM_TRACK_TEXTURES).rev() {
            if let Some(tex) = self.track_textures[i].take() {
                host.release_texture(tex);
            }
        }
        for i in (0..self.track_projectors.len()).rev() {
            let p = &mut self.track_projectors[i];
            if p.in_collision {
                host.erase_projector_collision(i);
                p.in_collision = false;
            }
            if let Some(frame) = p.frame.take() {
                host.unlink_frame(frame);
                host.release_frame(frame);
            }
            p.growing = false;
            p.scale = 0.0;
            p.hit_frame = None;
        }
        for i in (0..self.scratches.len()).rev() {
            let s = &mut self.scratches[i];
            if let Some(frame) = s.frame.take() {
                host.unlink_frame(frame);
                host.release_frame(frame);
            }
            s.car_id = None;
            s.car_frame = None;
            s.hits = 0;
        }
        for slot in &mut self.smoke_trails {
            if let Some(trail) = slot.take() {
                // `C_smoke_trail::GameDone` (`0x4aa400`): SetOn(false), LinkTo(NULL, 0), Release().
                host.set_frame_on(trail.frame, false);
                host.unlink_frame(trail.frame);
                host.release_frame(trail.frame);
            }
        }
        for slot in &mut self.cartridges {
            if let Some(cart) = slot.take() {
                host.unlink_frame(cart.frame);
                host.release_frame(cart.frame);
            }
        }
        for slot in &mut self.shotgun_shells {
            if let Some(shell) = slot.take() {
                host.unlink_frame(shell.frame);
                host.release_frame(shell.frame);
            }
        }
        for slot in &mut self.holes {
            if let Some(frame) = slot.take() {
                host.release_frame(frame);
            }
        }
        while let Some(frame) = self.hole_models.pop() {
            host.release_frame(frame);
        }
        for slot in &mut self.cartridge_sounds {
            if let Some(sound) = slot.take() {
                host.release_sound(sound);
            }
        }
        for slot in &mut self.shoot_sounds {
            if let Some(sound) = slot.take() {
                host.release_sound(sound);
            }
        }
        for slot in &mut self.shoot_lights {
            if let Some(light) = slot.light.take() {
                host.release_light(light);
            }
            slot.time = -1;
            slot.flags = 0;
        }
        for slot in &mut self.delayed_sounds {
            if let Some(sound) = slot.sound.take() {
                host.release_sound(sound);
            }
            slot.time = -1;
        }
        if let Some(sheet) = self.sheet.take() {
            host.release_frame(sheet);
        }
        if let Some(extra) = self.unknown_365c.take() {
            host.release_frame(extra);
        }
        if let Some(money) = self.money.take() {
            host.release_frame(money);
        }

        self.track_projector_next = 0;
        self.growing_projectors = 0;
        self.num_smoke_trails = 0;
        self.num_cartridges = 0;
        self.num_shotgun_shells = 0;
        self.num_holes = 0;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeMap, BTreeSet};

    #[derive(Default)]
    struct MockTrackHost {
        next_id: u32,
        live_textures: BTreeSet<TrackTextureHandle>,
        live_frames: BTreeSet<TrackFrameHandle>,
        live_sounds: BTreeSet<TrackSoundHandle>,
        live_lights: BTreeSet<TrackLightHandle>,
        progress: Vec<f32>,
        loaded_textures: Vec<TrackTextureSpec>,
        opened_models: Vec<String>,
        frame_names: BTreeMap<TrackFrameHandle, String>,
        debustized: Vec<TrackFrameHandle>,
        constructed_sounds: Vec<(TrackSoundHandle, u32, bool, bool)>,
        erased_collisions: Vec<usize>,
    }

    impl MockTrackHost {
        fn alloc_id(&mut self) -> u32 {
            self.next_id += 1;
            self.next_id
        }

        fn total_live(&self) -> usize {
            self.live_textures.len()
                + self.live_frames.len()
                + self.live_sounds.len()
                + self.live_lights.len()
        }
    }

    impl TrackResourcesHost for MockTrackHost {
        type Error = &'static str;

        fn show_progress(&mut self, progress: f32) -> Result<(), Self::Error> {
            self.progress.push(progress);
            Ok(())
        }

        fn create_texture(
            &mut self,
            spec: TrackTextureSpec,
        ) -> Result<Option<TrackTextureHandle>, Self::Error> {
            let h = TrackTextureHandle(self.alloc_id());
            assert!(self.live_textures.insert(h));
            self.loaded_textures.push(spec);
            Ok(Some(h))
        }

        fn release_texture(&mut self, texture: TrackTextureHandle) {
            assert!(self.live_textures.remove(&texture), "double-free texture");
        }

        fn create_projector(
            &mut self,
            mode: u32,
            orthogonal: bool,
            on: bool,
        ) -> Result<Option<TrackFrameHandle>, Self::Error> {
            assert_eq!(mode, PROJECTOR_MODE_BLEND);
            assert!(orthogonal);
            assert!(!on);
            let h = TrackFrameHandle(self.alloc_id());
            assert!(self.live_frames.insert(h));
            Ok(Some(h))
        }

        fn erase_projector_collision(&mut self, projector_index: usize) {
            self.erased_collisions.push(projector_index);
        }

        fn open_model(&mut self, filename: &str) -> Result<Option<TrackFrameHandle>, Self::Error> {
            self.opened_models.push(filename.to_string());
            let h = TrackFrameHandle(self.alloc_id());
            assert!(self.live_frames.insert(h));
            Ok(Some(h))
        }

        fn model_first_visual_child(&self, model: TrackFrameHandle) -> Option<TrackFrameHandle> {
            assert!(self.live_frames.contains(&model));
            Some(model)
        }

        fn find_child_frame(
            &self,
            model: TrackFrameHandle,
            child_name: &str,
        ) -> Option<TrackFrameHandle> {
            assert!(self.live_frames.contains(&model));
            assert!(matches!(child_name, CARTRIDGE_CHILD_NAME | HOLE_CHILD_NAME));
            Some(model)
        }

        fn create_visual_object_duplicate(
            &mut self,
            source: TrackFrameHandle,
        ) -> Result<Option<TrackFrameHandle>, Self::Error> {
            assert!(self.live_frames.contains(&source));
            let h = TrackFrameHandle(self.alloc_id());
            assert!(self.live_frames.insert(h));
            Ok(Some(h))
        }

        fn create_visual_object(&mut self) -> Result<Option<TrackFrameHandle>, Self::Error> {
            let h = TrackFrameHandle(self.alloc_id());
            assert!(self.live_frames.insert(h));
            Ok(Some(h))
        }

        fn set_frame_name(&mut self, frame: TrackFrameHandle, name: &str) {
            assert!(self.live_frames.contains(&frame));
            self.frame_names.insert(frame, name.to_string());
        }

        fn set_frame_on(&mut self, frame: TrackFrameHandle, _on: bool) {
            assert!(self.live_frames.contains(&frame));
        }

        fn unlink_frame(&mut self, frame: TrackFrameHandle) {
            assert!(self.live_frames.contains(&frame));
        }

        fn debustize_and_no_shadow(&mut self, frame: TrackFrameHandle) {
            assert!(self.live_frames.contains(&frame));
            self.debustized.push(frame);
        }

        fn release_frame(&mut self, frame: TrackFrameHandle) {
            assert!(self.live_frames.remove(&frame), "double-free frame");
        }

        fn create_sound(&mut self) -> Result<Option<TrackSoundHandle>, Self::Error> {
            let h = TrackSoundHandle(self.alloc_id());
            assert!(self.live_sounds.insert(h));
            Ok(Some(h))
        }

        fn construct_sound(
            &mut self,
            sound: TrackSoundHandle,
            sound_id: u32,
            looping: bool,
            on: bool,
        ) {
            assert!(self.live_sounds.contains(&sound));
            self.constructed_sounds.push((sound, sound_id, looping, on));
        }

        fn set_sound_on(&mut self, sound: TrackSoundHandle, _on: bool) {
            assert!(self.live_sounds.contains(&sound));
        }

        fn release_sound(&mut self, sound: TrackSoundHandle) {
            assert!(self.live_sounds.remove(&sound), "double-free sound");
        }

        fn create_shoot_light(
            &mut self,
            light_type: u32,
            diffuse: [f32; 3],
            diffuse_power: f32,
            mode: u32,
            on: bool,
        ) -> Result<Option<TrackLightHandle>, Self::Error> {
            assert_eq!(light_type, I3DLIGHT_POINT);
            assert_eq!(diffuse, [1.0, 1.0, 1.0]);
            assert_eq!(diffuse_power, 1.0);
            assert_eq!(mode, SHOOT_LIGHT_MODE);
            assert!(!on);
            let h = TrackLightHandle(self.alloc_id());
            assert!(self.live_lights.insert(h));
            Ok(Some(h))
        }

        fn unlink_and_turn_off_light(&mut self, light: TrackLightHandle) {
            assert!(self.live_lights.contains(&light));
        }

        fn release_light(&mut self, light: TrackLightHandle) {
            assert!(self.live_lights.remove(&light), "double-free light");
        }
    }

    #[test]
    fn intern_load_populates_all_native_tables_and_done_intern_releases_with_zero_leaks() {
        let mut owner = TrackResourcesOwner::new();
        let mut host = MockTrackHost::default();

        owner.intern_load(&mut host, true, true).unwrap();
        assert!(owner.intern_loaded);

        assert_eq!(
            host.progress,
            vec![
                PROGRESS_TEXTURES,
                PROGRESS_PROJECTORS,
                PROGRESS_SMOKE_TRAILS,
                PROGRESS_CARTRIDGES,
                PROGRESS_HOLES,
            ]
        );
        assert_eq!(host.loaded_textures, TRACK_TEXTURE_SPECS.to_vec());
        assert_eq!(
            host.opened_models,
            vec![
                "2stone.i3d",
                "2nabojnice.i3d",
                "2nabojniceb.i3d",
                "hole1.i3d",
                "hole2.i3d",
                "hole3.i3d",
                "9sheet.i3d",
                "9money.i3d",
            ]
        );

        assert_eq!(host.live_textures.len(), NUM_TRACK_TEXTURES);
        assert_eq!(owner.hole_models.len(), NUM_HOLE_MODELS);
        assert!(owner.holes.iter().all(Option::is_some));
        for frame in owner.hole_models.iter().chain(owner.holes.iter().flatten()) {
            assert_eq!(
                host.frame_names.get(frame).map(String::as_str),
                Some(HOLE_OBJECT_NAME)
            );
        }
        assert_eq!(
            owner.smoke_trails.iter().flatten().count(),
            MAX_SMOKE_TRAILS
        );
        assert_eq!(owner.cartridges.iter().flatten().count(), MAX_CARTRIDGES);
        assert_eq!(
            owner.shotgun_shells.iter().flatten().count(),
            MAX_SHOTGUN_SHELLS
        );
        assert_eq!(
            host.live_sounds.len(),
            CARTRIDGE_SOUNDS + NUM_SHOOT_SOUNDS + NUM_DELAYED_SOUNDS
        );
        assert_eq!(host.live_lights.len(), NUM_SHOOT_LIGHTS);
        assert_eq!(host.constructed_sounds.len(), NUM_DELAYED_SOUNDS);
        for &(_, id, looping, on) in &host.constructed_sounds {
            assert_eq!(id, SOUND_SHOT_WHIZZ);
            assert!(!looping);
            assert!(!on);
        }
        assert_eq!(
            host.debustized,
            vec![owner.sheet.unwrap(), owner.money.unwrap()]
        );

        // Simulate one active projector collision, run Done unlink pass, then full DoneIntern.
        owner.track_projectors[7].in_collision = true;
        owner.done_unlink(&mut host);
        assert_eq!(host.erased_collisions, vec![7]);
        assert!(owner.intern_loaded);
        assert!(host.total_live() > 0);

        owner.track_projectors[42].in_collision = true;
        assert!(owner.done_intern_release(&mut host));
        assert!(!owner.intern_loaded);
        assert_eq!(host.erased_collisions, vec![7, 42]);
        assert_eq!(host.total_live(), 0);
        // Second call is an idempotent no-op.
        assert!(!owner.done_intern_release(&mut host));
    }

    #[test]
    fn skipped_intern_load_only_emits_75_percent_progress_and_allocates_nothing() {
        let mut owner = TrackResourcesOwner::new();
        let mut host = MockTrackHost::default();
        owner.intern_load(&mut host, false, true).unwrap();
        assert!(!owner.intern_loaded);
        assert_eq!(host.progress, vec![PROGRESS_TEXTURES]);
        assert_eq!(host.total_live(), 0);
    }

    #[test]
    fn anim_preload_false_skips_stone_and_cartridge_models_but_loads_rest_and_tears_down_cleanly() {
        let mut owner = TrackResourcesOwner::new();
        let mut host = MockTrackHost::default();
        owner.intern_load(&mut host, true, false).unwrap();
        assert_eq!(owner.smoke_trails.iter().flatten().count(), 0);
        assert_eq!(owner.cartridges.iter().flatten().count(), 0);
        assert_eq!(owner.shotgun_shells.iter().flatten().count(), 0);
        assert_eq!(owner.hole_models.len(), NUM_HOLE_MODELS);
        assert_eq!(
            host.opened_models,
            vec![
                "hole1.i3d",
                "hole2.i3d",
                "hole3.i3d",
                "9sheet.i3d",
                "9money.i3d",
            ]
        );
        assert!(owner.done_intern_release(&mut host));
        assert_eq!(host.total_live(), 0);
    }

    #[test]
    fn cartridge_and_smoke_trail_init_fields_match_native_game_init() {
        let trail = SmokeTrailSlot::init_and_game_init(TrackFrameHandle(1));
        assert_eq!(trail.axis, [0.0, 1.0, 0.0]);
        assert!(!trail.set_states);
        assert_eq!(trail.radius, 0.1);
        assert!(trail.not_saved);
        assert!(!trail.use_coll);
        assert!(!trail.on);

        let mut cart = CartridgeSlot::init_and_game_init(TrackFrameHandle(2));
        assert_eq!(cart.axis, [0.0, 1.0, 0.0]);
        assert!(!cart.set_states);
        assert_eq!(cart.radius, 0.1);
        assert!(cart.level_only);
        assert!(cart.not_saved);
        assert!(!cart.use_coll);
        assert!(!cart.shotgun_shell);

        cart.set_shotgun_shell(true);
        assert!(cart.shotgun_shell);
        assert_eq!(cart.bounce, 0.2);
    }

    #[test]
    fn intern_load_releases_prototype_model_when_duplicate_fails() {
        struct FailDuplicateHost {
            inner: MockTrackHost,
        }
        impl TrackResourcesHost for FailDuplicateHost {
            type Error = &'static str;
            fn show_progress(&mut self, p: f32) -> Result<(), Self::Error> {
                self.inner.show_progress(p).map_err(|_| "progress")
            }
            fn create_texture(
                &mut self,
                s: TrackTextureSpec,
            ) -> Result<Option<TrackTextureHandle>, Self::Error> {
                self.inner.create_texture(s).map_err(|_| "tex")
            }
            fn release_texture(&mut self, t: TrackTextureHandle) {
                self.inner.release_texture(t);
            }
            fn create_projector(
                &mut self,
                m: u32,
                o: bool,
                on: bool,
            ) -> Result<Option<TrackFrameHandle>, Self::Error> {
                self.inner.create_projector(m, o, on).map_err(|_| "proj")
            }
            fn erase_projector_collision(&mut self, i: usize) {
                self.inner.erase_projector_collision(i);
            }
            fn open_model(&mut self, f: &str) -> Result<Option<TrackFrameHandle>, Self::Error> {
                self.inner.open_model(f).map_err(|_| "model")
            }
            fn model_first_visual_child(&self, m: TrackFrameHandle) -> Option<TrackFrameHandle> {
                self.inner.model_first_visual_child(m)
            }
            fn find_child_frame(&self, m: TrackFrameHandle, c: &str) -> Option<TrackFrameHandle> {
                self.inner.find_child_frame(m, c)
            }
            fn create_visual_object_duplicate(
                &mut self,
                _s: TrackFrameHandle,
            ) -> Result<Option<TrackFrameHandle>, Self::Error> {
                Err("injected duplicate failure")
            }
            fn create_visual_object(&mut self) -> Result<Option<TrackFrameHandle>, Self::Error> {
                self.inner.create_visual_object().map_err(|_| "vis")
            }
            fn set_frame_name(&mut self, f: TrackFrameHandle, n: &str) {
                self.inner.set_frame_name(f, n);
            }
            fn set_frame_on(&mut self, f: TrackFrameHandle, on: bool) {
                self.inner.set_frame_on(f, on);
            }
            fn unlink_frame(&mut self, f: TrackFrameHandle) {
                self.inner.unlink_frame(f);
            }
            fn debustize_and_no_shadow(&mut self, f: TrackFrameHandle) {
                self.inner.debustize_and_no_shadow(f);
            }
            fn release_frame(&mut self, f: TrackFrameHandle) {
                self.inner.release_frame(f);
            }
            fn create_sound(&mut self) -> Result<Option<TrackSoundHandle>, Self::Error> {
                self.inner.create_sound().map_err(|_| "snd")
            }
            fn construct_sound(&mut self, s: TrackSoundHandle, id: u32, l: bool, on: bool) {
                self.inner.construct_sound(s, id, l, on);
            }
            fn set_sound_on(&mut self, s: TrackSoundHandle, on: bool) {
                self.inner.set_sound_on(s, on);
            }
            fn release_sound(&mut self, s: TrackSoundHandle) {
                self.inner.release_sound(s);
            }
            fn create_shoot_light(
                &mut self,
                t: u32,
                d: [f32; 3],
                p: f32,
                m: u32,
                on: bool,
            ) -> Result<Option<TrackLightHandle>, Self::Error> {
                self.inner
                    .create_shoot_light(t, d, p, m, on)
                    .map_err(|_| "light")
            }
            fn unlink_and_turn_off_light(&mut self, l: TrackLightHandle) {
                self.inner.unlink_and_turn_off_light(l);
            }
            fn release_light(&mut self, l: TrackLightHandle) {
                self.inner.release_light(l);
            }
        }
        let mut owner = TrackResourcesOwner::new();
        let mut host = FailDuplicateHost {
            inner: MockTrackHost::default(),
        };
        assert_eq!(
            owner.intern_load(&mut host, true, true),
            Err("injected duplicate failure")
        );
        // Force teardown of everything stored before the failure: the temporary
        // prototype model must already have been released, leaving 0 live handles.
        owner.intern_loaded = true;
        owner.done_intern_release(&mut host);
        assert_eq!(host.inner.total_live(), 0);
    }
}
