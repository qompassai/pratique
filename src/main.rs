//! pratique CLI and MCP entry point.
//!
//! Usage:
//! - `pratique [--pack DIR] [--config FILE] serve` — MCP stdio server
//!   (the default when no subcommand is given).
//! - `pratique [--pack DIR] [--config FILE] check-text --lane L --kind K`
//!   — read a subject from stdin, print the verdict JSON.
//! - `pratique [--pack DIR] [--config FILE] check-asset` — read an asset
//!   subject as JSON from stdin, print the registration verdict JSON.
//! - `pratique [--pack DIR] [--config FILE] check-upload` — read an asset
//!   subject as JSON from stdin, print the upload-gate verdict JSON.
//!   Exits 3 when the overall verdict is deny, so an upload path can
//!   branch on the exit code; uploads never fail-open.
//! - `pratique [--pack DIR] [--config FILE] status` — print gate status.
//!
//! Startup is fail-closed: an unloadable pack or config exits nonzero
//! before anything is served or decided.

#![forbid(unsafe_code)]

use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use pratique::config::Config;
use pratique::core::{AssetSubject, Subject, Verdict, decide, decide_asset, decide_upload};
use pratique::mcp::Gate;
use pratique::rules::{load_pack, sha256_hex};
use pratique::{audit, status};

/// JSON shape of an asset subject on stdin (`check-asset`/`check-upload`).
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct AssetArgs {
    lane: String,
    #[serde(default)]
    stamp: Option<String>,
    #[serde(default)]
    character: Option<String>,
    #[serde(default)]
    models: Vec<String>,
    #[serde(default)]
    family: Option<String>,
}

fn fail(message: &str) -> ExitCode {
    eprintln!("pratique: {message}");
    ExitCode::from(2)
}

struct Cli {
    pack_flag: Option<PathBuf>,
    config_flag: Option<PathBuf>,
    subcommand: String,
    rest: Vec<String>,
}

fn parse_cli(args: &[String]) -> Result<Cli, String> {
    let mut pack_flag = None;
    let mut config_flag = None;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--pack" => {
                index += 1;
                pack_flag = Some(PathBuf::from(
                    args.get(index).ok_or("--pack needs a directory")?,
                ));
            }
            "--config" => {
                index += 1;
                config_flag = Some(PathBuf::from(
                    args.get(index).ok_or("--config needs a file")?,
                ));
            }
            _ => break,
        }
        index += 1;
    }
    let subcommand = args
        .get(index)
        .cloned()
        .unwrap_or_else(|| "serve".to_string());
    let rest = args[index + 1.min(args.len() - index)..].to_vec();
    Ok(Cli {
        pack_flag,
        config_flag,
        subcommand,
        rest,
    })
}

fn flag_value(args: &[String], name: &str) -> Option<String> {
    args.windows(2)
        .find(|pair| pair[0] == name)
        .map(|pair| pair[1].clone())
}

/// Load config + pack + audit path, or report the startup error.
fn boot(cli: &Cli) -> Result<(pratique::rules::LoadedPack, PathBuf, Config), String> {
    let config = Config::load(cli.config_flag.clone()).map_err(|err| err.to_string())?;
    let pack_dir = config.resolve_pack_dir(cli.pack_flag.clone());
    let pack = load_pack(&pack_dir, &config.modes).map_err(|err| err.to_string())?;
    let audit_log = config.resolve_audit_log(&pack);
    Ok((pack, audit_log, config))
}

fn run_check_text(cli: &Cli, pack: &pratique::rules::LoadedPack, audit_log: &Path) -> ExitCode {
    let lane = flag_value(&cli.rest, "--lane").unwrap_or_else(|| "ntranch".to_string());
    let kind = flag_value(&cli.rest, "--kind").unwrap_or_else(|| "generic".to_string());
    if lane != "ntranch" && lane != "qompass" {
        return fail(&format!("unknown lane: {lane}"));
    }
    let mut bytes = Vec::new();
    let limit = pratique::core::SUBJECT_BYTES_MAX as u64 + 1;
    if let Err(err) = std::io::stdin().lock().take(limit).read_to_end(&mut bytes) {
        return fail(&format!("cannot read stdin: {err}"));
    }
    let text = match String::from_utf8(bytes) {
        Ok(text) => text,
        Err(err) => return fail(&format!("subject is not valid UTF-8: {err}")),
    };
    let subject = match Subject::new(text, lane, kind) {
        Ok(subject) => subject,
        Err(err) => return fail(&err.to_string()),
    };
    let decision = match decide(pack, &subject) {
        Ok(decision) => decision,
        Err(err) => return fail(&err.to_string()),
    };
    let subject_hash = sha256_hex(subject.text.as_bytes());
    let records = audit::records_for(&decision, &subject_hash, &audit::now_timestamp());
    if let Err(err) = audit::append_records(audit_log, &records) {
        return fail(&format!("audit log write failed: {err}"));
    }
    match serde_json::to_string(&decision) {
        Ok(text) => {
            println!("{text}");
            ExitCode::SUCCESS
        }
        Err(err) => fail(&err.to_string()),
    }
}

fn run_check_asset(pack: &pratique::rules::LoadedPack, audit_log: &Path, upload: bool) -> ExitCode {
    // Read generously (twice the canonical bound): escaped or padded
    // JSON is larger than the canonical form AssetSubject enforces.
    let limit = pratique::core::SUBJECT_BYTES_MAX as u64 * 2 + 1;
    let mut bytes = Vec::new();
    if let Err(err) = std::io::stdin().lock().take(limit).read_to_end(&mut bytes) {
        return fail(&format!("cannot read stdin: {err}"));
    }
    let args: AssetArgs = match serde_json::from_slice(&bytes) {
        Ok(args) => args,
        Err(err) => return fail(&format!("asset subject is not valid JSON: {err}")),
    };
    if args.lane != "ntranch" && args.lane != "qompass" {
        return fail(&format!("unknown lane: {}", args.lane));
    }
    let subject = match AssetSubject::new(
        args.lane,
        args.stamp,
        args.character,
        args.models,
        args.family,
    ) {
        Ok(subject) => subject,
        Err(err) => return fail(&err.to_string()),
    };
    let decided = if upload {
        decide_upload(pack, &subject)
    } else {
        decide_asset(pack, &subject)
    };
    let decision = match decided {
        Ok(decision) => decision,
        Err(err) => return fail(&err.to_string()),
    };
    let records = audit::records_for(&decision, &subject.audit_hash(), &audit::now_timestamp());
    if let Err(err) = audit::append_records(audit_log, &records) {
        return fail(&format!("audit log write failed: {err}"));
    }
    match serde_json::to_string(&decision) {
        Ok(text) => {
            println!("{text}");
            if upload && decision.overall == Verdict::Deny {
                ExitCode::from(3)
            } else {
                ExitCode::SUCCESS
            }
        }
        Err(err) => fail(&err.to_string()),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cli = match parse_cli(&args) {
        Ok(cli) => cli,
        Err(message) => return fail(&message),
    };
    let (pack, audit_log, _config) = match boot(&cli) {
        Ok(booted) => booted,
        Err(message) => return fail(&message),
    };
    match cli.subcommand.as_str() {
        "serve" => {
            let gate = Gate::new(pack, audit_log);
            let stdin = std::io::stdin();
            let reader = BufReader::new(stdin.lock());
            let stdout = std::io::stdout();
            let mut writer = stdout.lock();
            match pratique::mcp::serve(reader, &mut writer, &gate) {
                Ok(()) => ExitCode::SUCCESS,
                Err(err) => fail(&format!("transport failure: {err}")),
            }
        }
        "status" => {
            let payload = status::gate_status(&pack, &audit_log);
            match serde_json::to_string(&payload) {
                Ok(text) => {
                    println!("{text}");
                    ExitCode::SUCCESS
                }
                Err(err) => fail(&err.to_string()),
            }
        }
        "check-text" => run_check_text(&cli, &pack, &audit_log),
        "check-asset" => run_check_asset(&pack, &audit_log, false),
        "check-upload" => run_check_asset(&pack, &audit_log, true),
        other => fail(&format!(
            "unknown subcommand {other:?}; expected serve, check-text, check-asset, check-upload, or status"
        )),
    }
}
