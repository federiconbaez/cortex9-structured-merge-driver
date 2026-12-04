pub mod git;
pub mod json;
pub mod toml;

use crate::ports::Codec;

/// Elige el codec por nombre de archivo (el `%P` que pasa git).
pub fn codec_for(path: &str) -> Option<Box<dyn Codec>> {
    let lower = path.to_ascii_lowercase();
    if lower.ends_with(".json") {
        return Some(Box::new(json::Json));
    }
    if lower.ends_with(".toml") || lower.ends_with("cargo.lock") || lower.ends_with("poetry.lock") {
        return Some(Box::new(toml::Toml));
    }
    None
}
