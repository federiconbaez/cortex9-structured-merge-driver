//! Árbol de datos neutro (JSON/TOML) con orden de claves.
#[derive(Clone, Debug, PartialEq)]
pub enum Tree {
    Null,
    Bool(bool),
    /// Número en su forma textual original: `1.0` y `1` son distintos a propósito (no se reformatea).
    Num(String),
    Str(String),
    /// Literal propio del formato (fecha TOML), comparado y reescrito por su texto.
    Raw(String),
    Arr(Vec<Tree>),
    Obj(Vec<(String, Tree)>),
}

impl Tree {
    pub fn get(&self, key: &str) -> Option<&Tree> {
        match self {
            Tree::Obj(kv) => kv.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn is_scalar(&self) -> bool {
        !matches!(self, Tree::Arr(_) | Tree::Obj(_))
    }

    /// Representación canónica de un escalar, usada como identidad.
    pub fn scalar_key(&self) -> Option<String> {
        match self {
            Tree::Null => Some("null".into()),
            Tree::Bool(b) => Some(b.to_string()),
            Tree::Num(n) => Some(format!("n:{n}")),
            Tree::Str(s) => Some(format!("s:{s}")),
            Tree::Raw(s) => Some(format!("r:{s}")),
            _ => None,
        }
    }

    /// Igualdad semántica: el orden de claves de los objetos no importa.
    pub fn same(&self, other: &Tree) -> bool {
        match (self, other) {
            (Tree::Obj(a), Tree::Obj(b)) => {
                a.len() == b.len()
                    && a.iter()
                        .all(|(k, v)| other.get(k).is_some_and(|w| v.same(w)))
            }
            (Tree::Arr(a), Tree::Arr(b)) => {
                a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.same(y))
            }
            _ => self == other,
        }
    }
}
