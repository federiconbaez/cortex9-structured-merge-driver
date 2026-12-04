//! Punta a punta: `git merge` real con el driver instalado contra el mismo merge sin driver.
use std::path::Path;
use std::process::Command;

fn git(dir: &Path, args: &[&str]) -> std::process::Output {
    Command::new("git")
        .arg("-C")
        .arg(dir)
        .args([
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "init.defaultBranch=main",
        ])
        .args(args)
        .output()
        .unwrap()
}

fn ok(dir: &Path, args: &[&str]) {
    let o = git(dir, args);
    assert!(
        o.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&o.stderr)
    );
}

fn scenario(dir: &Path, with_driver: bool) -> (bool, String) {
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir).unwrap();
    ok(dir, &["init", "-q"]);
    let w = |c: &str| std::fs::write(dir.join("package.json"), c).unwrap();
    w("{\n  \"dependencies\": {\n    \"react\": \"^18.3.1\",\n    \"zod\": \"^3.23.8\"\n  }\n}\n");
    if with_driver {
        let bin = env!("CARGO_BIN_EXE_smerge");
        let o = Command::new(bin)
            .current_dir(dir)
            .args(["install", "--attributes"])
            .output()
            .unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    }
    ok(dir, &["add", "."]);
    ok(dir, &["commit", "-qm", "base"]);
    ok(dir, &["checkout", "-qb", "a"]);
    w("{\n  \"dependencies\": {\n    \"react\": \"^18.3.1\",\n    \"react-dom\": \"^18.3.1\",\n    \"zod\": \"^3.23.8\"\n  }\n}\n");
    ok(dir, &["commit", "-qam", "a"]);
    ok(dir, &["checkout", "-q", "main"]);
    w("{\n  \"dependencies\": {\n    \"react\": \"^18.3.1\",\n    \"swr\": \"^2.2.5\",\n    \"zod\": \"^3.23.8\"\n  }\n}\n");
    ok(dir, &["commit", "-qam", "b"]);
    let m = git(dir, &["merge", "-q", "--no-edit", "a"]);
    (
        m.status.success(),
        std::fs::read_to_string(dir.join("package.json")).unwrap(),
    )
}

#[test]
fn real_git_merge_with_and_without_driver() {
    let root = std::env::temp_dir().join(format!("smerge-e2e-{}", std::process::id()));
    let (plain_ok, plain) = scenario(&root.join("plain"), false);
    assert!(
        !plain_ok && plain.contains("<<<<<<<"),
        "sin driver git debería marcar conflicto"
    );
    let (ok_, merged) = scenario(&root.join("driver"), true);
    assert!(ok_, "con driver la fusión debería ser limpia:\n{merged}");
    assert_eq!(
        merged,
        "{\n  \"dependencies\": {\n    \"react\": \"^18.3.1\",\n    \"swr\": \"^2.2.5\",\n    \"react-dom\": \"^18.3.1\",\n    \"zod\": \"^3.23.8\"\n  }\n}\n"
    );
    let _ = std::fs::remove_dir_all(&root);
}
