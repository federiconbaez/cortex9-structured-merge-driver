//! Caso de uso: fusionar tres textos; si queda conflicto semántico, devolver la fusión de texto con marcadores.
use crate::domain::merge::{merge3, Conflict};
use crate::ports::{Codec, PortError, TextFallback};

#[derive(Debug)]
pub enum Resolution {
    /// Fusión estructural completa.
    Clean(String),
    /// Conflictos semánticos (rutas) y texto con marcadores para que la persona resuelva.
    Conflicted {
        text: String,
        conflicts: Vec<Conflict>,
    },
    /// Alguna versión no se pudo parsear: se delega en la fusión de texto.
    Unparsed {
        text: String,
        reason: String,
        text_conflicts: usize,
    },
}

pub fn resolve(
    codec: &dyn Codec,
    fallback: &dyn TextFallback,
    base: &str,
    ours: &str,
    theirs: &str,
) -> Result<Resolution, PortError> {
    let parsed =
        (|| Ok::<_, PortError>((codec.parse(base)?, codec.parse(ours)?, codec.parse(theirs)?)))();
    let (b, o, t) = match parsed {
        Ok(x) => x,
        Err(e) => {
            let m = fallback.merge(base, ours, theirs)?;
            return Ok(Resolution::Unparsed {
                text: m.text,
                reason: e.0,
                text_conflicts: m.conflicts,
            });
        }
    };
    let merged = merge3(&b, &o, &t);
    if merged.conflicts.is_empty() {
        return Ok(Resolution::Clean(codec.render(&merged.tree, ours)?));
    }
    let m = fallback.merge(base, ours, theirs)?;
    Ok(Resolution::Conflicted {
        text: m.text,
        conflicts: merged.conflicts,
    })
}
