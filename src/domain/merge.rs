//! Fusión de tres vías sobre `Tree`.
use super::tree::Tree;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConflictKind {
    /// Ambos lados cambiaron el mismo valor de forma distinta.
    BothModified,
    /// Un lado borró lo que el otro modificó.
    ModifyDelete,
    /// Ambos lados agregaron la misma clave con valores distintos.
    BothAdded,
    /// Lista sin identidad ni semántica de conjunto modificada por ambos lados.
    Shape,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Conflict {
    pub path: String,
    pub kind: ConflictKind,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Merge {
    pub tree: Tree,
    pub conflicts: Vec<Conflict>,
}

/// Claves que, si existen y son únicas en todos los elementos, identifican elementos de una lista.
pub const IDENTITY_KEYS: &[&str] = &["name", "id", "key", "path", "package"];

pub fn merge3(base: &Tree, ours: &Tree, theirs: &Tree) -> Merge {
    let mut conflicts = Vec::new();
    let tree =
        merge_opt("", Some(base), Some(ours), Some(theirs), &mut conflicts).unwrap_or(Tree::Null);
    Merge { tree, conflicts }
}

fn eq(a: Option<&Tree>, b: Option<&Tree>) -> bool {
    match (a, b) {
        (Some(x), Some(y)) => x.same(y),
        (None, None) => true,
        _ => false,
    }
}

fn merge_opt(
    path: &str,
    b: Option<&Tree>,
    o: Option<&Tree>,
    t: Option<&Tree>,
    cs: &mut Vec<Conflict>,
) -> Option<Tree> {
    if eq(o, t) {
        return o.cloned();
    }
    if eq(o, b) {
        return t.cloned();
    }
    if eq(t, b) {
        return o.cloned();
    }
    let path_or_root = if path.is_empty() {
        "/".to_string()
    } else {
        path.to_string()
    };
    match (o, t) {
        (Some(Tree::Obj(ov)), Some(Tree::Obj(tv))) => {
            let empty = Vec::new();
            let bv = match b {
                Some(Tree::Obj(bv)) => bv,
                _ => &empty,
            };
            Some(Tree::Obj(merge_obj(path, bv, ov, tv, cs)))
        }
        (Some(Tree::Arr(oa)), Some(Tree::Arr(ta))) => {
            let empty = Vec::new();
            let ba = match b {
                Some(Tree::Arr(ba)) => ba,
                _ => &empty,
            };
            match merge_arr(path, ba, oa, ta, cs) {
                Some(v) => Some(Tree::Arr(v)),
                None => {
                    cs.push(Conflict {
                        path: path_or_root,
                        kind: ConflictKind::Shape,
                    });
                    o.cloned()
                }
            }
        }
        (Some(_), Some(_)) => {
            let kind = if b.is_some() {
                ConflictKind::BothModified
            } else {
                ConflictKind::BothAdded
            };
            cs.push(Conflict {
                path: path_or_root,
                kind,
            });
            o.cloned()
        }
        // Un lado borró y el otro modificó: se conserva el modificado y se marca conflicto.
        (None, Some(x)) | (Some(x), None) => {
            cs.push(Conflict {
                path: path_or_root,
                kind: ConflictKind::ModifyDelete,
            });
            Some(x.clone())
        }
        (None, None) => None,
    }
}

fn escape(k: &str) -> String {
    k.replace('~', "~0").replace('/', "~1")
}

fn lookup<'a>(kv: &'a [(String, Tree)], k: &str) -> Option<&'a Tree> {
    kv.iter().find(|(x, _)| x == k).map(|(_, v)| v)
}

fn merge_obj(
    path: &str,
    b: &[(String, Tree)],
    o: &[(String, Tree)],
    t: &[(String, Tree)],
    cs: &mut Vec<Conflict>,
) -> Vec<(String, Tree)> {
    let base_keys: BTreeSet<&str> = b.iter().map(|(k, _)| k.as_str()).collect();
    let mut values: BTreeMap<&str, Option<Tree>> = BTreeMap::new();
    for k in b.iter().chain(o).chain(t).map(|(k, _)| k.as_str()) {
        if values.contains_key(k) {
            continue;
        }
        let p = format!("{path}/{}", escape(k));
        values.insert(
            k,
            merge_opt(&p, lookup(b, k), lookup(o, k), lookup(t, k), cs),
        );
    }
    // Orden: el de `ours`; cada clave nueva de `theirs` va detrás de su predecesora en `theirs`
    // y de las claves que `ours` agregó a continuación de esa predecesora.
    let mut order: Vec<&str> = o.iter().map(|(k, _)| k.as_str()).collect();
    for (i, (k, _)) in t.iter().enumerate() {
        if order.contains(&k.as_str()) {
            continue;
        }
        let pred = t[..i]
            .iter()
            .rev()
            .map(|(k, _)| k.as_str())
            .find(|p| order.contains(p));
        let mut at = match pred {
            Some(p) => order
                .iter()
                .position(|x| *x == p)
                .map(|x| x + 1)
                .unwrap_or(order.len()),
            None => 0,
        };
        while at < order.len() && !base_keys.contains(order[at]) && lookup(t, order[at]).is_none() {
            at += 1;
        }
        order.insert(at, k.as_str());
    }
    order
        .into_iter()
        .filter_map(|k| values.remove(k).flatten().map(|v| (k.to_string(), v)))
        .collect()
}

/// Etiqueta de un elemento con identidad: `[name=react]`.
fn id_label(e: &Tree, key: &str) -> Option<String> {
    let id = match e.get(key)? {
        Tree::Str(s) => s.clone(),
        other => other.scalar_key()?,
    };
    Some(format!("[{key}={id}]"))
}

fn identity_key(arrays: [&[Tree]; 3]) -> Option<&'static str> {
    IDENTITY_KEYS.iter().copied().find(|key| {
        arrays.iter().all(|a| {
            let mut seen = BTreeSet::new();
            a.iter()
                .all(|e| id_label(e, key).is_some_and(|id| seen.insert(id)))
        }) && arrays.iter().any(|a| !a.is_empty())
    })
}

fn merge_arr(
    path: &str,
    b: &[Tree],
    o: &[Tree],
    t: &[Tree],
    cs: &mut Vec<Conflict>,
) -> Option<Vec<Tree>> {
    if let Some(key) = identity_key([b, o, t]) {
        let keyed = |a: &[Tree]| -> Vec<(String, Tree)> {
            a.iter()
                .map(|e| (id_label(e, key).unwrap_or_default(), e.clone()))
                .collect()
        };
        let merged = merge_obj(path, &keyed(b), &keyed(o), &keyed(t), cs);
        return Some(merged.into_iter().map(|(_, v)| v).collect());
    }
    let unique_scalars = |a: &[Tree]| {
        let mut seen = BTreeSet::new();
        a.iter()
            .all(|e| e.scalar_key().is_some_and(|k| seen.insert(k)))
    };
    if unique_scalars(b) && unique_scalars(o) && unique_scalars(t) {
        let key = |e: &Tree| e.scalar_key().unwrap_or_default();
        let bk: BTreeSet<String> = b.iter().map(key).collect();
        let tk: BTreeSet<String> = t.iter().map(key).collect();
        let mut out: Vec<Tree> = o
            .iter()
            .filter(|e| !(bk.contains(&key(e)) && !tk.contains(&key(e))))
            .cloned()
            .collect();
        for (i, e) in t.iter().enumerate() {
            let k = key(e);
            if bk.contains(&k) || out.iter().any(|x| key(x) == k) {
                continue;
            }
            let pred = t[..i]
                .iter()
                .rev()
                .map(key)
                .find(|p| out.iter().any(|x| key(x) == *p));
            let mut at = match pred {
                Some(p) => out
                    .iter()
                    .position(|x| key(x) == p)
                    .map(|x| x + 1)
                    .unwrap_or(out.len()),
                None => 0,
            };
            while at < out.len() && !bk.contains(&key(&out[at])) && !tk.contains(&key(&out[at])) {
                at += 1;
            }
            out.insert(at, e.clone());
        }
        return Some(out);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(x: &str) -> Tree {
        Tree::Str(x.into())
    }
    fn obj(kv: &[(&str, Tree)]) -> Tree {
        Tree::Obj(kv.iter().map(|(k, v)| (k.to_string(), v.clone())).collect())
    }
    fn keys(t: &Tree) -> Vec<String> {
        match t {
            Tree::Obj(kv) => kv.iter().map(|(k, _)| k.clone()).collect(),
            _ => vec![],
        }
    }

    #[test]
    fn trivial_cases() {
        let b = obj(&[("a", s("1"))]);
        let x = obj(&[("a", s("2"))]);
        assert_eq!(merge3(&b, &x, &x).tree, x);
        assert_eq!(merge3(&b, &b, &x).tree, x);
        assert_eq!(merge3(&b, &x, &b).tree, x);
    }

    #[test]
    fn both_add_different_dependencies_in_order() {
        let b = obj(&[("deps", obj(&[("a", s("1")), ("z", s("1"))]))]);
        let o = obj(&[("deps", obj(&[("a", s("1")), ("m", s("2")), ("z", s("1"))]))]);
        let t = obj(&[("deps", obj(&[("a", s("1")), ("n", s("3")), ("z", s("1"))]))]);
        let m = merge3(&b, &o, &t);
        assert!(m.conflicts.is_empty());
        assert_eq!(keys(m.tree.get("deps").unwrap()), ["a", "m", "n", "z"]);
    }

    #[test]
    fn same_key_different_values_conflicts() {
        let b = obj(&[("v", s("1"))]);
        let m = merge3(&b, &obj(&[("v", s("2"))]), &obj(&[("v", s("3"))]));
        assert_eq!(
            m.conflicts,
            vec![Conflict {
                path: "/v".into(),
                kind: ConflictKind::BothModified
            }]
        );
        let m = merge3(&obj(&[]), &obj(&[("n", s("2"))]), &obj(&[("n", s("3"))]));
        assert_eq!(m.conflicts[0].kind, ConflictKind::BothAdded);
    }

    #[test]
    fn modify_delete_conflicts() {
        let b = obj(&[("a", s("1")), ("b", s("1"))]);
        let o = obj(&[("b", s("1"))]);
        let t = obj(&[("a", s("2")), ("b", s("1"))]);
        let m = merge3(&b, &o, &t);
        assert_eq!(
            m.conflicts[0],
            Conflict {
                path: "/a".into(),
                kind: ConflictKind::ModifyDelete
            }
        );
        // borrar de un lado algo que el otro no tocó no es conflicto
        let m = merge3(&b, &o, &b);
        assert!(m.conflicts.is_empty() && m.tree.get("a").is_none());
    }

    #[test]
    fn scalar_sets_merge() {
        let arr = |v: &[&str]| Tree::Arr(v.iter().map(|x| s(x)).collect());
        let m = merge3(
            &arr(&["a", "b", "c"]),
            &arr(&["a", "c", "x"]),
            &arr(&["a", "b", "c", "y"]),
        );
        assert!(m.conflicts.is_empty());
        assert_eq!(m.tree, arr(&["a", "c", "x", "y"]));
    }

    #[test]
    fn identity_lists_merge_by_name() {
        let p = |n: &str, v: &str| obj(&[("name", s(n)), ("version", s(v))]);
        let b = Tree::Arr(vec![p("a", "1"), p("b", "1")]);
        let o = Tree::Arr(vec![p("a", "2"), p("b", "1")]);
        let t = Tree::Arr(vec![p("a", "1"), p("b", "1"), p("c", "1")]);
        let m = merge3(&b, &o, &t);
        assert!(m.conflicts.is_empty());
        assert_eq!(
            m.tree,
            Tree::Arr(vec![p("a", "2"), p("b", "1"), p("c", "1")])
        );
        let t2 = Tree::Arr(vec![p("a", "3"), p("b", "1")]);
        assert_eq!(merge3(&b, &o, &t2).conflicts[0].path, "/[name=a]/version");
    }

    #[test]
    fn positional_lists_changed_by_both_conflict() {
        let arr = |v: &[&str]| Tree::Arr(v.iter().map(|x| s(x)).collect());
        let m = merge3(
            &arr(&["a", "a"]),
            &arr(&["a", "a", "b"]),
            &arr(&["c", "a", "a"]),
        );
        assert_eq!(m.conflicts[0].kind, ConflictKind::Shape);
    }

    #[test]
    fn number_text_is_preserved() {
        let b = obj(&[("x", Tree::Num("1".into()))]);
        let o = obj(&[("x", Tree::Num("1.0".into()))]);
        assert_eq!(merge3(&b, &o, &b).tree, o);
    }
}
