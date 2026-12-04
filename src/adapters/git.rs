//! Integración con git: fusión de texto de respaldo y registro del driver.
use crate::ports::{PortError, TextFallback, TextMerge};
use std::path::Path;
use std::process::Command;

pub struct GitMergeFile;

impl TextFallback for GitMergeFile {
    fn merge(&self, base: &str, ours: &str, theirs: &str) -> Result<TextMerge, PortError> {
        let dir = std::env::temp_dir().join(format!("smerge-{}-{}", std::process::id(), nonce()));
        std::fs::create_dir_all(&dir).map_err(|e| PortError(e.to_string()))?;
        let (b, o, t) = (dir.join("base"), dir.join("ours"), dir.join("theirs"));
        for (p, c) in [(&b, base), (&o, ours), (&t, theirs)] {
            std::fs::write(p, c).map_err(|e| PortError(e.to_string()))?;
        }
        let out = Command::new("git")
            .args([
                "merge-file",
                "-p",
                "-L",
                "ours",
                "-L",
                "base",
                "-L",
                "theirs",
            ])
            .args([&o, &b, &t])
            .output()
            .map_err(|e| PortError(format!("git merge-file: {e}")));
        let _ = std::fs::remove_dir_all(&dir);
        let out = out?;
        // git merge-file devuelve la cantidad de conflictos (negativo/>127 es error).
        let code = out.status.code().unwrap_or(255);
        if !(0..=127).contains(&code) {
            return Err(PortError(String::from_utf8_lossy(&out.stderr).into_owned()));
        }
        Ok(TextMerge {
            text: String::from_utf8_lossy(&out.stdout).into_owned(),
            conflicts: code as usize,
        })
    }
}

fn nonce() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

/// Registra el driver en `.git/config` del repo y, si se pide, en `.git/info/attributes` (no versionado).
pub fn install(repo: &Path, binary: &str, attributes: bool) -> Result<Vec<String>, PortError> {
    let git = |args: &[&str]| -> Result<String, PortError> {
        let o = Command::new("git")
            .arg("-C")
            .arg(repo)
            .args(args)
            .output()
            .map_err(|e| PortError(e.to_string()))?;
        if !o.status.success() {
            return Err(PortError(
                String::from_utf8_lossy(&o.stderr).trim().to_string(),
            ));
        }
        Ok(String::from_utf8_lossy(&o.stdout).trim().to_string())
    };
    git(&[
        "config",
        "merge.smerge.name",
        "fusión estructural JSON/TOML (cortex9)",
    ])?;
    git(&[
        "config",
        "merge.smerge.driver",
        &format!("{binary} merge %O %A %B %P"),
    ])?;
    let mut done = vec!["git config merge.smerge.driver".to_string()];
    if attributes {
        let gitdir = git(&["rev-parse", "--git-dir"])?;
        let gitdir = repo.join(gitdir);
        let info = gitdir.join("info");
        std::fs::create_dir_all(&info).map_err(|e| PortError(e.to_string()))?;
        let path = info.join("attributes");
        let current = std::fs::read_to_string(&path).unwrap_or_default();
        let mut add = String::new();
        for pat in ["*.json", "*.toml"] {
            let line = format!("{pat} merge=smerge");
            if !current.lines().any(|l| l.trim() == line) {
                add.push_str(&line);
                add.push('\n');
            }
        }
        let mut next = current;
        if !next.is_empty() && !next.ends_with('\n') {
            next.push('\n');
        }
        next.push_str(&add);
        std::fs::write(&path, next).map_err(|e| PortError(e.to_string()))?;
        done.push(format!("{} (*.json, *.toml)", path.display()));
    }
    Ok(done)
}
