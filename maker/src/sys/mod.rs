//! Ce que Windows et le Mac font chacun à leur façon, sous les mêmes noms. Ce qui ne change pas vient de Peace Melody, tel quel.
#[cfg(any(windows, target_os = "macos"))]
#[path = "../../../source/src/sys/sortie.rs"]
mod sortie;
#[cfg(any(windows, target_os = "macos"))]
pub use sortie::{RETARDS, Son};
#[cfg(windows)]
pub mod windows;
#[cfg(windows)]
pub use self::windows::*;
#[cfg(target_os = "macos")]
pub mod mac;
#[cfg(target_os = "macos")]
pub use self::mac::*;
/// Ailleurs, seuls le moteur et ses essais marchent.
#[cfg(not(any(windows, target_os = "macos")))]
pub fn recolle(s: &str) -> String { s.into() }
