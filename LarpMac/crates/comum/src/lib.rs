//! larpmac-comum — shared code of the LarpMac Windows shell.
//!
//! Pure modules (compile and test anywhere):
//!   * `tema`      — the five themes (Sequoia, Tahoe/Liquid Glass, Golden Gate,
//!                   Leopard, System 1) and their glass palettes.
//!   * `ajustes`   — the `ajustes.txt` settings file (key=value, like WacOS).
//!   * `vidro`     — glass mathematics: continuous-corner (squircle) profile,
//!                   critically-damped spring that makes the specular light
//!                   follow the pointer, and the Snell lens profile used by
//!                   the refraction pass.
//!   * `nomes`     — executable names, shared-memory names, game blacklist.
//!
//! Windows-only modules (`win::*`, gated on `cfg(windows)`):
//!   * `win::dwm`      — DWM system backdrop (Acrylic/Mica), immersive dark,
//!                       rounded corners. This is the *genuine* compositor
//!                       blur behind every glass surface — see docs/VIDRO.md.
//!   * `win::desenho`  — Direct2D glass painting: tint, squircle clip path,
//!                       specular rim with pointer light, text (DirectWrite),
//!                       icons (HICON → D2D bitmap).
//!   * `win::registro` — HKCU registry surgery: hide-Windows-screens values
//!                       with exact backup/restore, folder→Finder takeover.
//!   * `win::captura`  — GDI screen capture behind a panel ("vidro real").
//!   * `win::janela`   — the tiny free-form glass-window runtime the small
//!                       apps are built on.
//!
//! Original implementation. The *design* follows the architecture documented
//! by the WacOS project (github.com/the-anonymous-vigilante/WacOS_2.0);
//! no WacOS source code is copied — WacOS is source-available, all rights
//! reserved. See docs/WACOS-ESTUDO.md.

pub mod ajustes;
pub mod nomes;
pub mod tema;
pub mod vidro;

#[cfg(windows)]
pub mod win;

pub use ajustes::Ajustes;
pub use tema::{Paleta, Tema};
