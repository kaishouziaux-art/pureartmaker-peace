//! PEACE Maker : un étang, des sons posés dessus, et une goutte qui les mélange en un seul.
pub mod fichier;
pub mod midi;
pub mod params;
pub mod son;
pub mod sys { pub fn recolle(s: &str) -> String { s.into() } }
