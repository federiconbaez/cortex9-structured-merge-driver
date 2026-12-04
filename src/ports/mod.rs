//! Puertos: codificación de formatos y fusión de texto de respaldo.
use crate::domain::tree::Tree;
use std::fmt;

#[derive(Debug)]
pub struct PortError(pub String);

impl fmt::Display for PortError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for PortError {}

pub trait Codec {
    fn parse(&self, text: &str) -> Result<Tree, PortError>;
    /// Escribe `tree` imitando el estilo de `ours` (sangría, comentarios, salto final).
    fn render(&self, tree: &Tree, ours: &str) -> Result<String, PortError>;
}

pub struct TextMerge {
    pub text: String,
    pub conflicts: usize,
}

pub trait TextFallback {
    fn merge(&self, base: &str, ours: &str, theirs: &str) -> Result<TextMerge, PortError>;
}
