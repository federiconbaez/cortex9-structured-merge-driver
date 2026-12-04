//! Oráculo: ediciones disjuntas aplicadas por dos ramas deben fusionarse exactamente como aplicar ambas.
use proptest::prelude::*;
use structured_merge_driver::domain::merge::merge3;
use structured_merge_driver::domain::tree::Tree;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

#[derive(Clone, Debug)]
enum Edit {
    SetTop(usize, String),
    SetSub(usize, String, String),
    DelSub(usize, String),
    AddSub(usize, String, String),
    ArrRemove(usize, String),
    ArrAppend(usize, String),
}

fn s(x: &str) -> Tree {
    Tree::Str(x.to_string())
}

fn base(r: &mut Rng) -> Tree {
    let n = 2 + r.below(5) as usize;
    let mut kv = Vec::new();
    for i in 0..n {
        let v = match r.below(3) {
            0 => s(&format!("v{}", r.below(100))),
            1 => Tree::Obj(
                (0..1 + r.below(4))
                    .map(|j| (format!("a{j}"), s(&format!("x{}", r.below(9)))))
                    .collect(),
            ),
            _ => Tree::Arr((0..r.below(4)).map(|j| s(&format!("e{j}"))).collect()),
        };
        kv.push((format!("k{i}"), v));
    }
    Tree::Obj(kv)
}

/// Todas las ediciones posibles, una por objetivo, repartidas al azar entre ours (1), theirs (2) o ninguna (0).
fn edits(b: &Tree, r: &mut Rng) -> (Vec<Edit>, Vec<Edit>) {
    let (mut o, mut t) = (Vec::new(), Vec::new());
    let Tree::Obj(kv) = b else { unreachable!() };
    for (i, (_, v)) in kv.iter().enumerate() {
        let mut push = |e: Edit, r: &mut Rng| match r.below(3) {
            1 => o.push(e),
            2 => t.push(e),
            _ => {}
        };
        match v {
            Tree::Str(_) => push(Edit::SetTop(i, format!("n{}", r.next() % 1000)), r),
            Tree::Obj(sub) => {
                for (k, _) in sub {
                    if r.below(2) == 0 {
                        push(Edit::SetSub(i, k.clone(), format!("m{}", r.below(1000))), r);
                    } else {
                        push(Edit::DelSub(i, k.clone()), r);
                    }
                }
                // Altas con nombres distintos por lado: nunca chocan.
                if r.below(2) == 0 {
                    o.push(Edit::AddSub(i, format!("o{}", r.below(50)), "nuevo".into()));
                }
                if r.below(2) == 0 {
                    t.push(Edit::AddSub(i, format!("t{}", r.below(50)), "nuevo".into()));
                }
            }
            Tree::Arr(items) => {
                for it in items {
                    if let Tree::Str(x) = it {
                        push(Edit::ArrRemove(i, x.clone()), r);
                    }
                }
                if r.below(2) == 0 {
                    o.push(Edit::ArrAppend(i, format!("oe{}", r.below(50))));
                }
                if r.below(2) == 0 {
                    t.push(Edit::ArrAppend(i, format!("te{}", r.below(50))));
                }
            }
            _ => {}
        }
    }
    (o, t)
}

fn apply(tree: &Tree, edits: &[Edit]) -> Tree {
    let Tree::Obj(mut kv) = tree.clone() else {
        unreachable!()
    };
    for e in edits {
        match e {
            Edit::SetTop(i, v) => kv[*i].1 = s(v),
            Edit::SetSub(i, k, v) | Edit::AddSub(i, k, v) => {
                if let Tree::Obj(sub) = &mut kv[*i].1 {
                    match sub.iter_mut().find(|(x, _)| x == k) {
                        Some(slot) => slot.1 = s(v),
                        None => sub.push((k.clone(), s(v))),
                    }
                }
            }
            Edit::DelSub(i, k) => {
                if let Tree::Obj(sub) = &mut kv[*i].1 {
                    sub.retain(|(x, _)| x != k);
                }
            }
            Edit::ArrRemove(i, x) => {
                if let Tree::Arr(a) = &mut kv[*i].1 {
                    a.retain(|y| y != &s(x));
                }
            }
            Edit::ArrAppend(i, x) => {
                if let Tree::Arr(a) = &mut kv[*i].1 {
                    if !a.contains(&s(x)) {
                        a.push(s(x));
                    }
                }
            }
        }
    }
    Tree::Obj(kv)
}

/// Normaliza listas de escalares (semántica de conjunto) para comparar.
fn norm(t: &Tree) -> Tree {
    match t {
        Tree::Obj(kv) => Tree::Obj(kv.iter().map(|(k, v)| (k.clone(), norm(v))).collect()),
        Tree::Arr(a) => {
            let mut v: Vec<Tree> = a.iter().map(norm).collect();
            v.sort_by_key(|x| x.scalar_key());
            Tree::Arr(v)
        }
        x => x.clone(),
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn disjoint_edits_merge_exactly(seed in 1u64..u64::MAX) {
        let mut r = Rng(seed);
        let b = base(&mut r);
        let (oe, te) = edits(&b, &mut r);
        let (o, t) = (apply(&b, &oe), apply(&b, &te));
        let mut both = oe.clone();
        both.extend(te.clone());
        let expected = apply(&b, &both);
        let m = merge3(&b, &o, &t);
        prop_assert!(m.conflicts.is_empty(), "conflictos inesperados {:?}", m.conflicts);
        prop_assert!(norm(&m.tree).same(&norm(&expected)), "\nbase {b:?}\nours {o:?}\ntheirs {t:?}\nmerge {:?}\nesperado {expected:?}", m.tree);
    }

    #[test]
    fn conflicts_are_symmetric_and_identity_holds(seed in 1u64..u64::MAX) {
        let mut r = Rng(seed);
        let b = base(&mut r);
        let (o, t) = (base(&mut r), base(&mut r));
        let mut a: Vec<String> = merge3(&b, &o, &t).conflicts.into_iter().map(|c| c.path).collect();
        let mut z: Vec<String> = merge3(&b, &t, &o).conflicts.into_iter().map(|c| c.path).collect();
        a.sort();
        z.sort();
        prop_assert_eq!(a, z);
        prop_assert_eq!(merge3(&b, &o, &o).tree, o.clone());
        prop_assert!(merge3(&b, &b, &t).tree.same(&t));
    }
}
