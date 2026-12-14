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

//! Versioned profiling observations for CLI and editor consumers.

use std::{
    fs::File,
    io::{self, Read, Write},
    path::Path,
    time::{Duration, Instant},
};

use anyhow::{Context, bail};
use serde::Serialize;
use serde_json::json;
use tcl_bigip_rest::{
    managed::NativeAppliance,
    profile::{RecordOrder, ReplayScope, TimingSample, attribute, disassemble, replay},
};

use super::remote::{
    auth::{ResolveOptions, resolve_credentials},
    rest,
};
use crate::cli::{ProfileCommand, ProfileConnection};

pub(crate) fn run(command: &ProfileCommand) -> anyhow::Result<u8> {
    match command {
        ProfileCommand::Timing {
            rule,
            source,
            samples,
            connection,
        } => {
            timing(connection, rule, *samples, source.as_deref())?;
        }
        ProfileCommand::Connections {
            client_server_port,
            connection,
        } => {
            let connections = appliance(connection)?.connections(*client_server_port)?;
            emit("connections", &connections)?;
        }
        ProfileCommand::Disassemble { bytecode } => {
            let listing = disassemble(&read_profile_file(bytecode)?)
                .context("disassembling deployed handler bytecode")?;
            emit("disassemble", &listing)?;
        }
        ProfileCommand::Replay {
            virtual_path,
            rule,
            event,
            file,
            since,
            newest_first,
            bytecode,
            connection,
        } => {
            let (log, order) = if let Some(path) = file {
                let log = read_profile_file(path)?;
                let order = if *newest_first {
                    RecordOrder::NewestFirst
                } else {
                    RecordOrder::OldestFirst
                };
                (log, order)
            } else {
                let since: jiff::Timestamp = since
                    .as_deref()
                    .context("missing log start timestamp")?
                    .parse()?;
                let log = appliance(connection)?
                    .ltm_log_since(&since.to_string())?
                    .unwrap_or_default();
                (log, RecordOrder::NewestFirst)
            };
            let scope = ReplayScope {
                virtual_path,
                rule,
                event,
            };
            let replay = replay(&log, &scope, order);
            let mut data = serde_json::to_value(&replay)?;
            if let Some(bytecode) = bytecode {
                data["attribution"] = serde_json::to_value(
                    attribute(&replay, &read_profile_file(bytecode)?)
                        .context("attributing the trace to deployed handler bytecode")?,
                )?;
            }
            data["scope"] = serde_json::to_value(scope)?;
            data["input_order"] = json!(match order {
                RecordOrder::OldestFirst => "oldest_first",
                RecordOrder::NewestFirst => "newest_first",
            });
            emit("replay", &data)?;
        }
    }
    Ok(0)
}

fn timing(
    connection: &ProfileConnection,
    rule: &str,
    samples: u32,
    source: Option<&Path>,
) -> anyhow::Result<()> {
    let appliance = appliance(connection)?;
    if samples == 1 && source.is_none() {
        return emit(
            "timing",
            &json!({"timing": appliance.rule_timing(rule)?, "execution_deltas": []}),
        );
    }
    let appliance = appliance.identify()?;
    let source = source.map(read_profile_file).transpose()?;
    let mut previous: Option<(Instant, TimingSample)> = None;
    for index in 0..samples {
        if index != 0 {
            std::thread::sleep(Duration::from_secs(5));
        }
        let current = appliance.profile_timing(rule)?;
        let observed_at = Instant::now();
        let deltas = previous.as_ref().map_or_else(Vec::new, |(time, sample)| {
            current.execution_deltas(sample, observed_at.duration_since(*time))
        });
        let source_matches = match &source {
            Some(local) => {
                let deployed = appliance.rule_source(rule)?;
                current
                    .timing
                    .generation
                    .is_some_and(|generation| deployed.generation() == Some(generation.0))
                    && deployed.value() == local
                    && appliance.current_identity()? == current.device
            }
            None => false,
        };
        emit(
            "timing",
            &json!({
                "device": current.device, "timing": current.timing,
                "execution_deltas": deltas, "source_matches": source_matches,
            }),
        )?;
        previous = Some((observed_at, current));
    }
    Ok(())
}

fn read_profile_file(path: &Path) -> anyhow::Result<String> {
    const LIMIT: u64 = 16 * 1024 * 1024;
    let mut content = String::new();
    File::open(path)
        .with_context(|| format!("opening profile input {}", path.display()))?
        .take(LIMIT + 1)
        .read_to_string(&mut content)?;
    if content.len() as u64 > LIMIT {
        bail!("profile input exceeds 16 MiB");
    }
    Ok(content)
}

fn appliance(connection: &ProfileConnection) -> anyhow::Result<NativeAppliance> {
    let creds = resolve_credentials(&ResolveOptions {
        host: connection.host.as_deref(),
        user: connection.user.as_deref(),
        password: None,
        port: connection.port,
        ssh_port: None,
        interactive: !connection.no_prompt,
    })
    .map_err(anyhow::Error::msg)?;
    Ok(rest::appliance(&creds, connection.insecure, 30.0)?)
}

fn emit(kind: &str, data: &impl Serialize) -> anyhow::Result<()> {
    let mut stdout = io::stdout().lock();
    serde_json::to_writer(
        &mut stdout,
        &json!({"schema_version": 1, "kind": kind, "data": data}),
    )?;
    writeln!(stdout)?;
    stdout.flush()?;
    Ok(())
}
