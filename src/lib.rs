//! cortex9-structured-merge-driver: fusión de tres vías por estructura para JSON y TOML.
//!
//! Capas: `domain` (árbol y merge3, puro) ← `ports` (Codec, TextFallback) ← `adapters` (JSON, TOML, git) ← `app`.
pub mod adapters;
pub mod app;
pub mod domain;
pub mod ports;
