// tcl-lsp — a language server and toolchain for Tcl
// Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU Affero General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU Affero General Public License for more details.
//
// You should have received a copy of the GNU Affero General Public License
// along with this program.  If not, see <https://www.gnu.org/licenses/>.
//
// SPDX-License-Identifier: AGPL-3.0-or-later

//! `f5 fetch` — pull SCF/UCS from a live BIG-IP device.
//!
//! Handles credential resolution, transport dispatch, and the arg surfaces; the
//! REST flow (UCS save → ranged download → `ucs_to_scf` →
//! cache-dir/`latest`/`fetch.meta`) and the SSH flow are both implemented but
//! exercised only against a live device.
//!
//! Two transports are supported: `rest` (iControl REST over HTTPS) and `ssh`
//! (the in-process pure-Rust `russh` client + SFTP subsystem — see
//! [`super::remote::ssh`]). `auto` (the default) tries REST first and falls back
//! to SSH when REST cannot connect.

use std::path::{Path, PathBuf};

use jiff::Timestamp;

use super::remote::auth::{Credentials, ResolveOptions, resolve_credentials, xdg_cache_dir};
use super::remote::{rest, ssh};
use tcl_bigip_rest::api::Error as RestError;
use tcl_bigip_rest::appliance::{Appliance, UcsCollectionError, UcsName};
use tcl_bigip_rest::transport;

/// Parameters for [`run_fetch`].
pub struct FetchArgs<'a> {
    pub host: Option<&'a str>,
    pub user: Option<&'a str>,
    pub password: Option<&'a str>,
    pub port: Option<u16>,
    pub ssh_port: Option<u16>,
    pub transport: &'a str,
    pub fmt: &'a str,
    pub insecure: bool,
    pub timeout: f64,
    pub output: Option<&'a str>,
    pub no_prompt: bool,
    pub print_path: bool,
}

/// A fetched config bundle + provenance.
struct FetchResult {
    host: String,
    transport: String,
    fmt: String,
    fetched_at: Timestamp,
    scf: String,
    ucs: Option<Vec<u8>>,
}

/// Run `f5 fetch`, returning the process exit code (0 / 2).
#[must_use]
pub fn run_fetch(args: &FetchArgs) -> u8 {
    let creds = match resolve_credentials(&ResolveOptions {
        host: args.host,
        user: args.user,
        password: args.password,
        port: args.port,
        ssh_port: args.ssh_port,
        interactive: !args.no_prompt,
    }) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("error: {e}");
            return 2;
        }
    };

    let result = match fetch_scf(&creds, args) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("error: fetch failed: {e}");
            return 2;
        }
    };

    if args.output == Some("-") {
        print!("{}", result.scf);
        return 0;
    }

    let out_dir = match resolve_output_dir(args.output, &result) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("error: fetch failed: {e}");
            return 2;
        }
    };
    if let Err(e) = write_result(&result, &out_dir) {
        eprintln!("error: fetch failed: {e}");
        return 2;
    }
    if args.print_path {
        println!("{}", out_dir.display());
    } else {
        eprintln!(
            "fetched {} from {} via {} -> {}",
            result.fmt,
            result.host,
            result.transport,
            out_dir.display()
        );
    }
    0
}

/// Dispatch the transport. `auto` tries REST first and falls back to SSH only
/// after the transport confirms that the initial REST request was never sent.
fn fetch_scf(creds: &Credentials, args: &FetchArgs) -> Result<FetchResult, String> {
    match args.transport {
        "rest" => via_rest(creds, args).map_err(|error| error.to_string()),
        "ssh" => via_ssh(creds, args),
        _ => match via_rest(creds, args) {
            Ok(r) => Ok(r),
            Err(error) if can_fall_back(&error) => via_ssh(creds, args),
            Err(other) => Err(other.to_string()),
        },
    }
}

fn can_fall_back(error: &RestError) -> bool {
    matches!(error, RestError::Transport(source)
        if source.delivery() == transport::Delivery::NotSent
            && matches!(source, transport::Error::Connect(_)))
}

/// Build the remote artefact name for a fetch started at `fetched_at`.
///
/// Millisecond (not second) resolution plus the calling process's PID: two
/// fetches against the same device — each `f5-query` invocation is its own
/// process — started within the same millisecond would otherwise still
/// derive the identical remote filename and one save/download could clobber
/// or read the other's artefact.
fn fetch_artefact_name(fetched_at: Timestamp) -> String {
    format!(
        "f5_fetch_{}_{}",
        fetched_at.as_millisecond(),
        std::process::id()
    )
}

/// The live SSH flow: save the config on the device via `tmsh`, pull the
/// artefact back over the SFTP subsystem, and (for a UCS-only fetch) reconstruct
/// the SCF locally.
fn via_ssh(creds: &Credentials, args: &FetchArgs) -> Result<FetchResult, String> {
    let fetched_at = Timestamp::now();
    let name = fetch_artefact_name(fetched_at);
    let (scf_text, ucs_data) = ssh::fetch(creds, args.fmt, args.timeout, &name)?;
    Ok(FetchResult {
        host: creds.host.clone(),
        transport: "ssh".to_owned(),
        fmt: args.fmt.to_owned(),
        fetched_at,
        scf: scf_text,
        ucs: ucs_data,
    })
}

/// Check REST connectivity before the UCS collection workflow.
fn rest_appliance(
    creds: &Credentials,
    args: &FetchArgs,
) -> Result<Appliance<transport::Client>, RestError> {
    let api = rest::api(creds, args.insecure, args.timeout)?;
    if args.transport == "auto" {
        api.version()?;
    }
    Ok(Appliance::new(api))
}

/// Collect a UCS and reconstruct the SCF locally. Live REST mutation
/// remains disabled while the UCS creation and cleanup contract is qualified.
fn via_rest(creds: &Credentials, args: &FetchArgs) -> Result<FetchResult, RestError> {
    let fetched_at = Timestamp::now();
    let name = UcsName::new(fetch_artefact_name(fetched_at))?;
    let appliance = rest_appliance(creds, args)?;
    let mut ucs_data = Vec::new();
    let _receipt = appliance
        .collect_ucs(&name, &mut ucs_data, 256 * 1024 * 1024)
        .map_err(|error| match error {
            UcsCollectionError::Save { source, .. } if can_fall_back(&source) => source,
            other => RestError::Response(other.to_string()),
        })?;
    let scf_text = tcl_bigip_io::ucs_to_scf(&ucs_data, false)
        .map_err(|e| RestError::Response(e.to_string()))?;
    let keep_ucs = matches!(args.fmt, "ucs" | "both");
    Ok(FetchResult {
        host: creds.host.clone(),
        transport: "rest".to_owned(),
        fmt: args.fmt.to_owned(),
        fetched_at,
        scf: scf_text,
        ucs: keep_ucs.then_some(ucs_data),
    })
}

/// Resolve the artefact output directory. An explicit `-o DIR` is created
/// verbatim; otherwise the XDG cache layout
/// (`<cache>/<safe-host>/<UTC-timestamp>/`) is used, with a `latest` symlink.
fn resolve_output_dir(explicit: Option<&str>, result: &FetchResult) -> Result<PathBuf, String> {
    if let Some(explicit) = explicit {
        let out = PathBuf::from(explicit);
        std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
        return Ok(out);
    }
    let timestamp = result.fetched_at.strftime("%Y%m%dT%H%M%SZ").to_string();
    let base = xdg_cache_dir().join(safe_host_dir(&result.host));
    let out = base.join(&timestamp);
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    update_latest_symlink(&base.join("latest"), &out);
    Ok(out)
}

/// Sanitise a host into a directory-safe component.
fn safe_host_dir(host: &str) -> String {
    host.chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, '.' | '_' | '-') {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// Point `link` at `target` (by basename). Silently skips on filesystems
/// without symlink support.
fn update_latest_symlink(link: &Path, target: &Path) {
    let Some(name) = target.file_name() else {
        return;
    };
    if link.is_symlink() || link.exists() {
        let _ = std::fs::remove_file(link);
    }
    #[cfg(unix)]
    let _ = std::os::unix::fs::symlink(name, link);
    #[cfg(not(unix))]
    let _ = name;
}

fn format_fetch_timestamp(timestamp: Timestamp) -> String {
    let nanos = timestamp.subsec_nanosecond();
    let precision = if nanos == 0 {
        0
    } else if nanos % 1_000_000 == 0 {
        3
    } else if nanos % 1_000 == 0 {
        6
    } else {
        9
    };
    jiff::fmt::temporal::DateTimePrinter::new()
        .precision(Some(precision))
        .timestamp_to_string(&timestamp)
}

/// Write `config.scf`, optionally `config.ucs`, and `fetch.meta` into `out_dir`.
fn write_result(result: &FetchResult, out_dir: &Path) -> Result<(), String> {
    std::fs::write(out_dir.join("config.scf"), &result.scf).map_err(|e| e.to_string())?;
    if let Some(ucs) = &result.ucs {
        std::fs::write(out_dir.join("config.ucs"), ucs).map_err(|e| e.to_string())?;
    }
    let meta = format!(
        "host = {}\ntransport = {}\nformat = {}\nfetched_at = {}\n",
        result.host,
        result.transport,
        result.fmt,
        format_fetch_timestamp(result.fetched_at),
    );
    std::fs::write(out_dir.join("fetch.meta"), meta).map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fetch_timestamp_keeps_rfc3339_fractional_precision() {
        for (nanos, expected) in [
            (0, "1970-01-01T00:00:00Z"),
            (100_000_000, "1970-01-01T00:00:00.100Z"),
            (100_100_000, "1970-01-01T00:00:00.100100Z"),
            (100_100_001, "1970-01-01T00:00:00.100100001Z"),
        ] {
            assert_eq!(
                format_fetch_timestamp(Timestamp::new(0, nanos).unwrap()),
                expected
            );
        }
    }

    #[test]
    fn fetch_artefact_name_differs_within_the_same_second() {
        let base = Timestamp::now();
        let a = fetch_artefact_name(base);
        let b = fetch_artefact_name(
            base.checked_add(jiff::SignedDuration::from_millis(1))
                .unwrap(),
        );
        assert_ne!(
            a, b,
            "two fetches within the same second must not derive the same remote artefact name"
        );
    }

    #[test]
    fn fetch_artefact_name_is_stable_for_the_same_instant() {
        let at = Timestamp::now();
        assert_eq!(fetch_artefact_name(at), fetch_artefact_name(at));
    }

    #[test]
    fn fetch_artefact_name_embeds_the_process_id() {
        // Distinguishes concurrent `f5-query` invocations (separate
        // processes) that land in the same millisecond, e.g. a fast batch
        // launch of several fetches.
        let name = fetch_artefact_name(Timestamp::now());
        assert!(name.ends_with(&format!("_{}", std::process::id())));
    }
}
