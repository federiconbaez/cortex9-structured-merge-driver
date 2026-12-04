//! JSON con orden de claves y números exactos; la sangría y el salto final se copian de `ours`.
use crate::domain::tree::Tree;
use crate::ports::{Codec, PortError};
use std::collections::HashMap;

pub struct Json;

/// Parser JSON estricto (RFC 8259) que conserva el texto de los números y el orden de claves.
struct P<'a> {
    s: &'a [u8],
    i: usize,
}

impl P<'_> {
    fn err<T>(&self, what: &str) -> Result<T, PortError> {
        let line = self.s[..self.i.min(self.s.len())]
            .iter()
            .filter(|b| **b == b'\n')
            .count()
            + 1;
        Err(PortError(format!("JSON inválido en línea {line}: {what}")))
    }
    fn ws(&mut self) {
        while self.i < self.s.len() && matches!(self.s[self.i], b' ' | b'\t' | b'\n' | b'\r') {
            self.i += 1;
        }
    }
    fn lit(&mut self, w: &str, t: Tree) -> Result<Tree, PortError> {
        if self.s[self.i..].starts_with(w.as_bytes()) {
            self.i += w.len();
            Ok(t)
        } else {
            self.err("literal inesperado")
        }
    }
    fn value(&mut self, depth: usize) -> Result<Tree, PortError> {
        if depth > 256 {
            return self.err("anidamiento excesivo");
        }
        self.ws();
        match self.s.get(self.i) {
            None => self.err("fin inesperado"),
            Some(b'{') => {
                self.i += 1;
                let mut kv: Vec<(String, Tree)> = Vec::new();
                self.ws();
                if self.s.get(self.i) == Some(&b'}') {
                    self.i += 1;
                    return Ok(Tree::Obj(kv));
                }
                loop {
                    self.ws();
                    if self.s.get(self.i) != Some(&b'"') {
                        return self.err("se esperaba una clave");
                    }
                    let k = self.string()?;
                    if kv.iter().any(|(x, _)| *x == k) {
                        return self.err(&format!("clave duplicada {k:?}"));
                    }
                    self.ws();
                    if self.s.get(self.i) != Some(&b':') {
                        return self.err("se esperaba ':'");
                    }
                    self.i += 1;
                    let v = self.value(depth + 1)?;
                    kv.push((k, v));
                    self.ws();
                    match self.s.get(self.i) {
                        Some(b',') => self.i += 1,
                        Some(b'}') => {
                            self.i += 1;
                            return Ok(Tree::Obj(kv));
                        }
                        _ => return self.err("se esperaba ',' o '}'"),
                    }
                }
            }
            Some(b'[') => {
                self.i += 1;
                let mut a = Vec::new();
                self.ws();
                if self.s.get(self.i) == Some(&b']') {
                    self.i += 1;
                    return Ok(Tree::Arr(a));
                }
                loop {
                    a.push(self.value(depth + 1)?);
                    self.ws();
                    match self.s.get(self.i) {
                        Some(b',') => self.i += 1,
                        Some(b']') => {
                            self.i += 1;
                            return Ok(Tree::Arr(a));
                        }
                        _ => return self.err("se esperaba ',' o ']'"),
                    }
                }
            }
            Some(b'"') => Ok(Tree::Str(self.string()?)),
            Some(b't') => self.lit("true", Tree::Bool(true)),
            Some(b'f') => self.lit("false", Tree::Bool(false)),
            Some(b'n') => self.lit("null", Tree::Null),
            Some(b'-' | b'0'..=b'9') => {
                let st = self.i;
                while self.i < self.s.len()
                    && matches!(
                        self.s[self.i],
                        b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9'
                    )
                {
                    self.i += 1;
                }
                let txt = std::str::from_utf8(&self.s[st..self.i]).unwrap_or_default();
                let digits = txt.trim_start_matches('-');
                let leading_zero = digits.len() > 1
                    && digits.starts_with('0')
                    && digits.as_bytes()[1].is_ascii_digit();
                if txt.parse::<f64>().is_err()
                    || txt.starts_with('+')
                    || txt.ends_with('.')
                    || leading_zero
                {
                    return self.err(&format!("número inválido {txt}"));
                }
                Ok(Tree::Num(txt.to_string()))
            }
            Some(_) => self.err("valor inesperado"),
        }
    }
    fn string(&mut self) -> Result<String, PortError> {
        let st = self.i;
        self.i += 1;
        while self.i < self.s.len() {
            match self.s[self.i] {
                b'\\' => self.i += 2,
                b'"' => {
                    self.i += 1;
                    let raw = std::str::from_utf8(&self.s[st..self.i])
                        .map_err(|e| PortError(e.to_string()))?;
                    return serde_json::from_str::<String>(raw)
                        .map_err(|e| PortError(format!("string inválido: {e}")));
                }
                _ => self.i += 1,
            }
        }
        self.err("string sin cerrar")
    }
}

pub fn parse_json(text: &str) -> Result<Tree, PortError> {
    let mut p = P {
        s: text.trim_start_matches('\u{feff}').as_bytes(),
        i: 0,
    };
    let v = p.value(0)?;
    p.ws();
    if p.i != p.s.len() {
        return p.err("contenido sobrante");
    }
    Ok(v)
}

/// Sangría de la primera línea anidada; `None` si el documento es de una sola línea.
pub fn detect_indent(text: &str) -> Option<String> {
    let mut lines = text.lines();
    lines.next()?;
    lines
        .find(|l| !l.trim().is_empty())
        .map(|l| {
            l.chars()
                .take_while(|c| *c == ' ' || *c == '\t')
                .collect::<String>()
        })
        .filter(|s| !s.is_empty())
}

/// Estilo de cada contenedor de `ours`: si estaba en una sola línea y si tenía espacio tras `{`/`[`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Style {
    inline: bool,
    padded: bool,
}

/// Recorre el texto JSON de `ours` y anota, por ruta (`/a/0/b`), el estilo de cada objeto o lista.
fn scan_styles(text: &str) -> HashMap<String, Style> {
    enum Frame {
        Obj {
            path: String,
            line: usize,
            key: Option<String>,
            padded: bool,
        },
        Arr {
            path: String,
            line: usize,
            idx: usize,
            padded: bool,
        },
    }
    let mut out = HashMap::new();
    let mut stack: Vec<Frame> = Vec::new();
    let cs: Vec<char> = text.chars().collect();
    let (mut i, mut line) = (0usize, 0usize);
    let mut last_str: Option<String> = None;
    let child_path = |stack: &Vec<Frame>| -> String {
        match stack.last() {
            None => String::new(),
            Some(Frame::Obj { path, key, .. }) => {
                format!("{path}/{}", key.clone().unwrap_or_default())
            }
            Some(Frame::Arr { path, idx, .. }) => format!("{path}/{idx}"),
        }
    };
    while i < cs.len() {
        let c = cs[i];
        match c {
            '\n' => line += 1,
            '"' => {
                let mut s = String::new();
                i += 1;
                while i < cs.len() && cs[i] != '"' {
                    if cs[i] == '\\' {
                        i += 1;
                    }
                    if let Some(ch) = cs.get(i) {
                        s.push(*ch);
                    }
                    i += 1;
                }
                last_str = Some(s);
            }
            ':' => {
                if let Some(Frame::Obj { key, .. }) = stack.last_mut() {
                    *key = last_str.take();
                }
            }
            ',' => {
                if let Some(Frame::Arr { idx, .. }) = stack.last_mut() {
                    *idx += 1;
                }
            }
            '{' | '[' => {
                let path = child_path(&stack);
                let padded = cs.get(i + 1) == Some(&' ');
                stack.push(if c == '{' {
                    Frame::Obj {
                        path,
                        line,
                        key: None,
                        padded,
                    }
                } else {
                    Frame::Arr {
                        path,
                        line,
                        idx: 0,
                        padded,
                    }
                });
            }
            '}' | ']' => {
                if let Some(f) = stack.pop() {
                    let (path, start, padded) = match f {
                        Frame::Obj {
                            path, line, padded, ..
                        }
                        | Frame::Arr {
                            path, line, padded, ..
                        } => (path, line, padded),
                    };
                    out.insert(
                        path,
                        Style {
                            inline: start == line,
                            padded,
                        },
                    );
                }
            }
            _ => {}
        }
        i += 1;
    }
    out
}

struct Writer<'a> {
    /// Documento de una línea: sin espacios tras `,` ni `:`.
    compact: bool,
    indent: &'a str,
    styles: &'a HashMap<String, Style>,
    out: String,
}

impl Writer<'_> {
    fn scalar(&mut self, t: &Tree) {
        match t {
            Tree::Null => self.out.push_str("null"),
            Tree::Bool(b) => self.out.push_str(if *b { "true" } else { "false" }),
            Tree::Num(n) => self.out.push_str(n),
            Tree::Str(s) | Tree::Raw(s) => self
                .out
                .push_str(&serde_json::to_string(s).unwrap_or_default()),
            Tree::Arr(_) | Tree::Obj(_) => {}
        }
    }

    fn write(&mut self, t: &Tree, path: &str, depth: usize, force_inline: bool) {
        let (open, close, empty) = match t {
            Tree::Arr(a) => ('[', ']', a.is_empty()),
            Tree::Obj(kv) => ('{', '}', kv.is_empty()),
            other => return self.scalar(other),
        };
        if empty {
            self.out.push(open);
            self.out.push(close);
            return;
        }
        let style = self.styles.get(path).copied();
        let inline = force_inline || style.is_some_and(|s| s.inline);
        let pad = if inline && style.is_some_and(|s| s.padded) {
            " "
        } else {
            ""
        };
        self.out.push(open);
        self.out.push_str(pad);
        let items: Vec<(Option<&str>, &Tree)> = match t {
            Tree::Arr(a) => a.iter().map(|x| (None, x)).collect(),
            Tree::Obj(kv) => kv.iter().map(|(k, v)| (Some(k.as_str()), v)).collect(),
            _ => Vec::new(),
        };
        for (n, (k, v)) in items.iter().enumerate() {
            if n > 0 {
                self.out.push(',');
                if inline && !self.compact {
                    self.out.push(' ');
                }
            }
            if !inline {
                self.out.push('\n');
                self.out.push_str(&self.indent.repeat(depth + 1));
            }
            let child = match k {
                Some(k) => {
                    self.out
                        .push_str(&serde_json::to_string(k).unwrap_or_default());
                    self.out.push_str(if self.compact { ":" } else { ": " });
                    format!("{path}/{k}")
                }
                None => format!("{path}/{n}"),
            };
            self.write(v, &child, depth + 1, inline);
        }
        if inline {
            self.out.push_str(pad);
        } else {
            self.out.push('\n');
            self.out.push_str(&self.indent.repeat(depth));
        }
        self.out.push(close);
    }
}

impl Codec for Json {
    fn parse(&self, text: &str) -> Result<Tree, PortError> {
        parse_json(text)
    }

    fn render(&self, tree: &Tree, ours: &str) -> Result<String, PortError> {
        let styles = scan_styles(ours);
        let indent = detect_indent(ours);
        let compact = indent.is_none();
        let ind = indent.unwrap_or_default();
        let mut w = Writer {
            compact,
            indent: &ind,
            styles: &styles,
            out: String::new(),
        };
        w.write(tree, "", 0, compact);
        let mut out = w.out;
        if ours.ends_with('\n') {
            out.push('\n');
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_preserves_style() {
        for src in [
            "{\n  \"b\": 1,\n  \"a\": [1.50, true, null]\n}\n",
            "{\n\t\"x\": {\n\t\t\"y\": \"z\"\n\t},\n\t\"e\": [],\n\t\"o\": { \"k\": [1, 2] }\n}",
            "{\n    \"lib\": [\n        \"dom\"\n    ],\n    \"s\": \"a\\\"b\"\n}\n",
            "{\"k\":1e3}",
        ] {
            let t = Json.parse(src).unwrap();
            assert_eq!(Json.render(&t, src).unwrap(), src);
        }
    }

    #[test]
    fn invalid_json() {
        for bad in [
            "01",
            "-012",
            "{,}",
            "{\"a\":1,}",
            "[1 2]",
            "01x",
            "{\"a\":1,\"a\":2}",
            "\"sin cierre",
            "+1",
            "[1.]",
        ] {
            assert!(Json.parse(bad).is_err(), "{bad}");
        }
        assert_eq!(Json.parse("\"\\u00e9\"").unwrap(), Tree::Str("é".into()));
    }
}
