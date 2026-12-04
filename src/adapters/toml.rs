//! TOML con `toml_edit`: se parchea el documento de `ours`, así se conservan comentarios y formato de lo no tocado.
use crate::domain::tree::Tree;
use crate::ports::{Codec, PortError};
use toml_edit::{Array, ArrayOfTables, DocumentMut, InlineTable, Item, Table, Value};

pub struct Toml;

fn value_tree(v: &Value) -> Tree {
    match v {
        Value::String(s) => Tree::Str(s.value().clone()),
        Value::Integer(i) => Tree::Num(i.display_repr().trim().to_string()),
        Value::Float(f) => Tree::Num(f.display_repr().trim().to_string()),
        Value::Boolean(b) => Tree::Bool(*b.value()),
        Value::Datetime(d) => Tree::Raw(d.value().to_string()),
        Value::Array(a) => Tree::Arr(a.iter().map(value_tree).collect()),
        Value::InlineTable(t) => Tree::Obj(
            t.iter()
                .map(|(k, v)| (k.to_string(), value_tree(v)))
                .collect(),
        ),
    }
}

fn item_tree(i: &Item) -> Tree {
    match i {
        Item::None => Tree::Null,
        Item::Value(v) => value_tree(v),
        Item::Table(t) => table_tree(t),
        Item::ArrayOfTables(a) => Tree::Arr(a.iter().map(table_tree).collect()),
    }
}

fn table_tree(t: &Table) -> Tree {
    Tree::Obj(
        t.iter()
            .map(|(k, v)| (k.to_string(), item_tree(v)))
            .collect(),
    )
}

fn new_value(t: &Tree) -> Result<Value, PortError> {
    Ok(match t {
        Tree::Null => return Err(PortError("TOML no admite null".into())),
        Tree::Bool(b) => Value::from(*b),
        Tree::Str(s) => Value::from(s.as_str()),
        Tree::Num(n) | Tree::Raw(n) => n
            .parse::<Value>()
            .map_err(|e| PortError(format!("literal {n}: {e}")))?,
        Tree::Arr(a) => {
            let mut arr = Array::new();
            for x in a {
                arr.push(new_value(x)?);
            }
            Value::Array(arr)
        }
        Tree::Obj(kv) => {
            let mut it = InlineTable::new();
            for (k, v) in kv {
                it.insert(k, new_value(v)?);
            }
            Value::InlineTable(it)
        }
    })
}

fn patch_value(v: &mut Value, target: &Tree) -> Result<(), PortError> {
    if value_tree(v).same(target) {
        return Ok(());
    }
    match (v, target) {
        (Value::InlineTable(it), Tree::Obj(kv)) => {
            let mut old: Vec<(toml_edit::Key, Value)> = Vec::new();
            let keys: Vec<String> = it.iter().map(|(k, _)| k.to_string()).collect();
            for k in keys {
                if let Some(e) = it.remove_entry(&k) {
                    old.push(e);
                }
            }
            for (k, tv) in kv {
                match old.iter().position(|(ok, _)| ok.get() == k) {
                    Some(p) => {
                        let (key, mut val) = old.remove(p);
                        patch_value(&mut val, tv)?;
                        it.insert_formatted(&key, val);
                    }
                    None => {
                        it.insert(k, new_value(tv)?);
                    }
                }
            }
            Ok(())
        }
        (Value::Array(arr), Tree::Arr(items)) => {
            let old: Vec<Value> = arr.iter().cloned().collect();
            let decor_like = old.last().map(|x| x.decor().clone());
            let (trailing, comma) = (arr.trailing().clone(), arr.trailing_comma());
            let mut out = Array::new();
            for t in items {
                let reused = old.iter().find(|o| value_tree(o).same(t)).cloned();
                let val = match reused {
                    Some(v) => v,
                    None => {
                        let mut v = new_value(t)?;
                        if let Some(d) = &decor_like {
                            *v.decor_mut() = d.clone();
                        }
                        v
                    }
                };
                out.push_formatted(val);
            }
            out.set_trailing(trailing);
            out.set_trailing_comma(comma);
            *arr = out;
            Ok(())
        }
        (v, t) => {
            let decor = v.decor().clone();
            *v = new_value(t)?;
            *v.decor_mut() = decor;
            Ok(())
        }
    }
}

fn patch_item(item: &mut Item, target: &Tree) -> Result<(), PortError> {
    if item_tree(item).same(target) {
        return Ok(());
    }
    match (item, target) {
        (Item::Table(t), Tree::Obj(kv)) => patch_table(t, kv),
        (Item::Value(v), t) => patch_value(v, t),
        (Item::ArrayOfTables(aot), Tree::Arr(items))
            if items.iter().all(|x| matches!(x, Tree::Obj(_))) =>
        {
            let old: Vec<Table> = aot.iter().cloned().collect();
            let mut out = ArrayOfTables::new();
            for (i, t) in items.iter().enumerate() {
                let Tree::Obj(kv) = t else {
                    return Err(PortError("se esperaba una tabla".into()));
                };
                let mut tbl = old
                    .iter()
                    .find(|o| table_tree(o).same(t))
                    .cloned()
                    .or_else(|| old.get(i).cloned())
                    .unwrap_or_default();
                patch_table(&mut tbl, kv)?;
                out.push(tbl);
            }
            *aot = out;
            Ok(())
        }
        (item, t) => {
            *item = Item::Value(new_value(t)?);
            Ok(())
        }
    }
}

fn patch_table(t: &mut Table, target: &[(String, Tree)]) -> Result<(), PortError> {
    let keys: Vec<String> = t.iter().map(|(k, _)| k.to_string()).collect();
    let mut old: Vec<(toml_edit::Key, Item)> = Vec::new();
    for k in keys {
        if let Some(e) = t.remove_entry(&k) {
            old.push(e);
        }
    }
    for (k, tv) in target {
        match old.iter().position(|(ok, _)| ok.get() == k) {
            Some(p) => {
                let (key, mut item) = old.remove(p);
                patch_item(&mut item, tv)?;
                t.insert_formatted(&key, item);
            }
            None => {
                let item = match tv {
                    // Una tabla nueva con subtablas se escribe como sección; si es plana, en línea.
                    Tree::Obj(kv) if kv.iter().any(|(_, v)| matches!(v, Tree::Obj(_))) => {
                        let mut nt = Table::new();
                        patch_table(&mut nt, kv)?;
                        Item::Table(nt)
                    }
                    other => Item::Value(new_value(other)?),
                };
                t.insert(k, item);
            }
        }
    }
    Ok(())
}

impl Codec for Toml {
    fn parse(&self, text: &str) -> Result<Tree, PortError> {
        let doc: DocumentMut = text
            .parse()
            .map_err(|e| PortError(format!("TOML inválido: {e}")))?;
        Ok(table_tree(doc.as_table()))
    }

    fn render(&self, tree: &Tree, ours: &str) -> Result<String, PortError> {
        let mut doc: DocumentMut = ours
            .parse()
            .map_err(|e| PortError(format!("TOML inválido: {e}")))?;
        let Tree::Obj(kv) = tree else {
            return Err(PortError("la raíz de un TOML debe ser una tabla".into()));
        };
        patch_table(doc.as_table_mut(), kv)?;
        Ok(doc.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unchanged_document_is_byte_identical() {
        let src = "# encabezado\n[package]\nname = \"x\" # nombre\nversion = \"0.1.0\"\n\n[dependencies]\nserde = { version = \"1\", features = [\"derive\"] }\n";
        let t = Toml.parse(src).unwrap();
        assert_eq!(Toml.render(&t, src).unwrap(), src);
    }

    #[test]
    fn patch_keeps_comments_and_adds_key() {
        let src = "[dependencies]\n# serialización\nserde = \"1\"\nrand = \"0.8\"\n";
        let mut t = Toml.parse(src).unwrap();
        if let Tree::Obj(kv) = &mut t {
            if let Tree::Obj(deps) = &mut kv[0].1 {
                deps.insert(1, ("clap".into(), Tree::Str("4".into())));
            }
        }
        let out = Toml.render(&t, src).unwrap();
        assert_eq!(
            out,
            "[dependencies]\n# serialización\nserde = \"1\"\nclap = \"4\"\nrand = \"0.8\"\n"
        );
    }

    #[test]
    fn datetimes_roundtrip() {
        let src = "when = 1979-05-27T07:32:00Z\n";
        let t = Toml.parse(src).unwrap();
        assert_eq!(
            t,
            Tree::Obj(vec![(
                "when".into(),
                Tree::Raw("1979-05-27T07:32:00Z".into())
            )])
        );
        assert_eq!(Toml.render(&t, src).unwrap(), src);
    }
}
