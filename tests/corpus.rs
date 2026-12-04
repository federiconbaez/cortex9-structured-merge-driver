//! Corpus de escenarios reales con resultado esperado escrito a mano.
use std::path::{Path, PathBuf};
use structured_merge_driver::adapters::{codec_for, git::GitMergeFile};
use structured_merge_driver::app::{resolve, Resolution};

fn cases() -> Vec<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus");
    let mut v: Vec<PathBuf> = std::fs::read_dir(root)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    v.sort();
    v
}

fn ext(dir: &Path) -> String {
    std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .find_map(|n| n.strip_prefix("base.").map(str::to_string))
        .unwrap()
}

#[test]
fn corpus_matches_expected() {
    let mut clean = 0;
    let mut kept_conflict = 0;
    let cs = cases();
    assert_eq!(cs.len(), 24);
    for dir in &cs {
        let e = ext(dir);
        let codec = codec_for(&format!("x.{e}")).unwrap();
        let read = |n: &str| std::fs::read_to_string(dir.join(format!("{n}.{e}"))).unwrap();
        let res = resolve(
            codec.as_ref(),
            &GitMergeFile,
            &read("base"),
            &read("ours"),
            &read("theirs"),
        )
        .unwrap();
        let name = dir.file_name().unwrap().to_string_lossy().to_string();
        if dir.join("CONFLICT").exists() {
            match res {
                Resolution::Conflicted { text, conflicts } => {
                    assert!(!conflicts.is_empty());
                    assert!(text.contains("<<<<<<< ours"), "{name}: faltan marcadores");
                    kept_conflict += 1;
                }
                other => panic!("{name}: se esperaba conflicto y salió {other:?}"),
            }
        } else {
            match res {
                Resolution::Clean(text) => {
                    assert_eq!(text, read("expected"), "{name}");
                    clean += 1;
                }
                other => panic!("{name}: se esperaba fusión limpia y salió {other:?}"),
            }
        }
    }
    assert_eq!((clean, kept_conflict), (18, 6));
}
