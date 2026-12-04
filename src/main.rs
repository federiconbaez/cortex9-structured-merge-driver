use clap::{Parser, Subcommand};
use std::path::PathBuf;
use std::process::ExitCode;
use structured_merge_driver::adapters::{codec_for, git};
use structured_merge_driver::app::{resolve, Resolution};

/// Merge driver de git que fusiona JSON y TOML por estructura y sólo deja conflicto cuando es semántico.
///
/// Instalación en un repo:
///   smerge install --attributes
/// o, versionado para todo el equipo, en .gitattributes:
///   *.json merge=smerge
///   *.toml merge=smerge
#[derive(Parser)]
#[command(version, verbatim_doc_comment)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Modo driver: smerge merge %O %A %B %P (escribe el resultado en %A)
    Merge {
        base: PathBuf,
        ours: PathBuf,
        theirs: PathBuf,
        path: Option<String>,
    },
    /// Fusiona tres archivos y escribe en -o (o stdout)
    Files {
        base: PathBuf,
        ours: PathBuf,
        theirs: PathBuf,
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
    /// Registra el driver en el repo actual
    Install {
        /// Activar también para *.json y *.toml en .git/info/attributes
        #[arg(long)]
        attributes: bool,
    },
}

fn read(p: &PathBuf) -> Result<String, String> {
    std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))
}

fn run(
    base: &PathBuf,
    ours: &PathBuf,
    theirs: &PathBuf,
    name: &str,
    out: Option<&PathBuf>,
) -> Result<bool, String> {
    let codec =
        codec_for(name).ok_or_else(|| format!("{name}: formato no soportado (JSON, TOML)"))?;
    let (b, o, t) = (read(base)?, read(ours)?, read(theirs)?);
    let res = resolve(codec.as_ref(), &git::GitMergeFile, &b, &o, &t).map_err(|e| e.0)?;
    let (text, clean) = match res {
        Resolution::Clean(text) => {
            eprintln!("smerge: {name}: fusión estructural limpia");
            (text, true)
        }
        Resolution::Conflicted { text, conflicts } => {
            eprintln!(
                "smerge: {name}: {} conflicto(s) semántico(s):",
                conflicts.len()
            );
            for c in &conflicts {
                eprintln!("  {:?} en {}", c.kind, c.path);
            }
            (text, false)
        }
        Resolution::Unparsed {
            text,
            reason,
            text_conflicts,
        } => {
            eprintln!("smerge: {name}: no se pudo parsear ({reason}); fusión de texto");
            (text, text_conflicts == 0)
        }
    };
    match out {
        Some(p) => std::fs::write(p, text).map_err(|e| format!("{}: {e}", p.display()))?,
        None => print!("{text}"),
    }
    Ok(clean)
}

fn main() -> ExitCode {
    let r = match Cli::parse().cmd {
        Cmd::Merge {
            base,
            ours,
            theirs,
            path,
        } => {
            let name = path.unwrap_or_else(|| ours.display().to_string());
            run(&base, &ours, &theirs, &name, Some(&ours))
        }
        Cmd::Files {
            base,
            ours,
            theirs,
            output,
        } => {
            let name = ours.display().to_string();
            run(&base, &ours, &theirs, &name, output.as_ref())
        }
        Cmd::Install { attributes } => {
            let bin = std::env::current_exe()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|_| "smerge".into());
            git::install(std::path::Path::new("."), &bin, attributes)
                .map(|done| {
                    for d in done {
                        println!("ok: {d}");
                    }
                    true
                })
                .map_err(|e| e.0)
        }
    };
    match r {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::from(2)
        }
    }
}
