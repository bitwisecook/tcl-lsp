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

//! Import one versioned private BIG-IP profile-default capture via the SCF parser.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

use anyhow::{Context, Result, bail, ensure};
use bigip_conf::parser::{
    ShellTokenKind, extract_blocks, parse_properties, shell_tokens, tokenise_header,
};
use tcl_bigip_schema::{BigipRegistry, ValueKind};

use crate::util::write_if_changed;

struct Profile {
    kind: String,
    fields: Vec<(String, String)>,
}

fn read_profile_rows(source: &str) -> Result<BTreeMap<String, Profile>> {
    let mut depth = 0usize;
    for token in shell_tokens(source) {
        ensure!(
            token.complete,
            "incomplete SCF word at byte {}",
            token.range.start
        );
        match token.kind {
            ShellTokenKind::Open => depth += 1,
            ShellTokenKind::Close => {
                depth = depth
                    .checked_sub(1)
                    .context("unmatched closing SCF brace")?;
            }
            ShellTokenKind::Word | ShellTokenKind::Newline => {}
        }
    }
    ensure!(depth == 0, "SCF capture has an unclosed stanza");

    let schema = BigipRegistry::build();
    let mut profiles = BTreeMap::new();
    for block in extract_blocks(source) {
        let header = tokenise_header(&block.header);
        let [module, object, tail @ ..] = header.as_slice() else {
            continue;
        };
        if module != "ltm" || object != "profile" {
            continue;
        }
        let [profile_type, _name] = tail else {
            bail!("expected a profile type and name in {}", block.header);
        };
        let fields = parse_properties(&block.body);
        if fields.iter().any(|(field, value)| {
            field == "defaults-from" && !matches!(value.as_str(), "" | "none" | "\"none\"")
        }) {
            continue;
        }
        let kind = format!("profile {profile_type}");
        let mut defaults = Vec::new();
        for (field, value) in fields {
            if field == "defaults-from" {
                continue;
            }
            let is_list = schema
                .property("ltm", &kind, &[&field])
                .is_some_and(|property| {
                    property.value_type == ValueKind::List
                        || property.shape_kind == Some(ValueKind::List)
                });
            let value = if is_list {
                value
                    .strip_prefix('{')
                    .and_then(|inner| inner.strip_suffix('}'))
                    .map_or(value.as_str(), str::trim)
                    .to_owned()
            } else {
                value
            };
            defaults.push((field, value));
        }
        let key: String = profile_type
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .map(|ch| ch.to_ascii_uppercase())
            .collect();
        ensure!(
            !key.is_empty(),
            "profile type contains no letters or digits: {profile_type}"
        );
        let row = Profile {
            kind: format!("ltm {kind}"),
            fields: defaults,
        };
        ensure!(
            profiles.insert(key, row).is_none(),
            "more than one root profile for {profile_type}"
        );
    }
    ensure!(
        !profiles.is_empty(),
        "SCF capture contains no root ltm profiles"
    );
    Ok(profiles)
}

fn count(bytes: &mut Vec<u8>, count: usize) -> Result<()> {
    bytes.extend(u32::try_from(count)?.to_le_bytes());
    Ok(())
}

fn text(bytes: &mut Vec<u8>, text: &str) -> Result<()> {
    count(bytes, text.len())?;
    bytes.extend(text.as_bytes());
    Ok(())
}

fn encode(source: &str, version: &str) -> Result<Vec<u8>> {
    let parts: Vec<u16> = version
        .split('.')
        .map(str::parse)
        .collect::<Result<_, _>>()
        .context("BIG-IP version components must be unsigned 16-bit integers")?;
    let version: [u16; 4] = parts
        .try_into()
        .map_err(|_| anyhow::anyhow!("supply the exact four-component BIG-IP version"))?;
    let profiles = read_profile_rows(source)?;
    let mut bytes = Vec::new();
    count(&mut bytes, profiles.len())?;
    for (profile, row) in profiles {
        text(&mut bytes, &profile)?;
        text(&mut bytes, &row.kind)?;
        count(&mut bytes, row.fields.len())?;
        for (field, value) in row.fields {
            text(&mut bytes, &field)?;
            text(&mut bytes, &value)?;
            bytes.push(1);
            for part in version {
                bytes.extend(part.to_le_bytes());
            }
            bytes.push(0);
        }
    }
    Ok(bytes)
}

pub(crate) fn run(input: &Path, version: &str, output: &Path, check: bool) -> Result<ExitCode> {
    let source = fs::read_to_string(input)
        .with_context(|| format!("reading private SCF capture {}", input.display()))?;
    let bytes = encode(&source, version)?;
    if check {
        let current = fs::read(output).with_context(|| format!("reading {}", output.display()))?;
        ensure!(
            current == bytes,
            "profile snapshot differs at {}",
            output.display()
        );
    } else {
        write_if_changed(output, bytes)?;
    }
    println!(
        "profile-defaults: {version} snapshot verified at {}",
        output.display()
    );
    Ok(ExitCode::SUCCESS)
}
