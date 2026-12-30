# Third-party notices

This repository is licensed under the terms in [LICENSE](LICENSE).

Rust dependencies are locked in [Cargo.lock](Cargo.lock). Direct dependencies are pinned in the crate manifests: wgpu 24.0.5 (MIT OR Apache-2.0), winit 0.30.12 (Apache-2.0 OR MIT), pollster 0.4.0 (MIT OR Apache-2.0), bytemuck 1.24.0 (MIT OR Apache-2.0), glam 0.29.3 (MIT OR Apache-2.0), png 0.17.16 (MIT OR Apache-2.0), cpal 0.15.3 (Apache-2.0), lewton 0.10.2 (MIT OR Apache-2.0), windows-sys 0.52.0 (MIT OR Apache-2.0), and libc 0.2.191 (MIT OR Apache-2.0). Optional Engine Lab dependencies egui, egui-wgpu and egui-winit 0.31.1 use MIT OR Apache-2.0. Transitive dependency versions are fixed by Cargo.lock; consult package license and notice files when redistributing a built application.

Optional compressed `.bik` and `.avi` FMV playback invokes an external user-installed `ffmpeg` executable as a subprocess; `ffmpeg` is not bundled, linked, or distributed with this repository.

Read-only layout adaptations in `crates/lhr-assets` use MIT-licensed `b4rtt/mafia-workbench`, revision `9f1edbfbc20ab2ac57e66d4f8a444127e92d602e`: `fourds.js`, `dta.js`, `textdb.js`, `scene.js`, `cache.js`, `detectors.js`, and format constants. This includes the bounded 4DS/DTA layouts, TextDB and scene/cache/script-serialization structures. TGA, menu-definition and font-metric decoders are independently implemented. Copyright (c) 2026 Roman Šimr. The complete upstream license and copyright notice are preserved in [crates/lhr-assets/UPSTREAM_LICENSE](crates/lhr-assets/UPSTREAM_LICENSE). The Rust code adds bounded reads, explicit errors, stricter validation and synthetic tests. It does not include proprietary assets, decompiler output or editing tools.

REA and Ghidra are external reverse-engineering tools used during development. Their binaries and outputs are not distributed here. Mafia game assets and trademarks are not included and remain the property of their respective owners.
