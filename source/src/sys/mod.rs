//! Ce que Windows et le Mac font chacun à leur façon, sous les mêmes noms.
mod sortie;
pub use sortie::{RETARDS, Son};
#[cfg(windows)]
pub mod windows;
#[cfg(windows)]
pub use self::windows::*;
#[cfg(target_os = "macos")]
pub mod mac;
#[cfg(target_os = "macos")]
pub use self::mac::*;
