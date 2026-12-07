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
use tcl_bigip::parser::{
    ShellTokenKind, extract_blocks, parse_properties, shell_tokens, tokenise_header,
};
use tcl_bigip_schema::{BigipRegistry, ValueKind};

use crate::util::write_if_changed;

/// A parentless `ltm profile` stanza: its name and its properties.
type RootStanza = (String, Vec<(String, String)>);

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

    // A kind's root is its parentless stanza. BIG-IP 21.1 ships further parentless stanzas of some kinds (for example
    // `ltm profile tcp s3-tcp`, `ltm profile fastl4 security-fastL4`, `ltm profile http http-transparent`); on the
    // appliance these are not the kind's root, and the root is the stanza named after its kind (owner decision,
    // 2026-12-07; evidence/bigip/shipped-profile-defaults-21.1.md). So when a kind has several parentless stanzas,
    // the one whose name matches the kind is taken and the others are skipped.
    let mut roots: BTreeMap<String, Vec<RootStanza>> = BTreeMap::new();
    for block in extract_blocks(source) {
        let header = tokenise_header(&block.header);
        let [module, object, tail @ ..] = header.as_slice() else {
            continue;
        };
        if module != "ltm" || object != "profile" {
            continue;
        }
        let [profile_type, name] = tail else {
            bail!("expected a profile type and name in {}", block.header);
        };
        let fields = parse_properties(&block.body);
        if fields.iter().any(|(field, value)| {
            field == "defaults-from" && !matches!(value.as_str(), "" | "none" | "\"none\"")
        }) {
            continue;
        }
        roots
            .entry(profile_type.clone())
            .or_default()
            .push((name.clone(), fields));
    }

    let schema = BigipRegistry::build();
    let mut profiles = BTreeMap::new();
    for (profile_type, candidates) in roots {
        let fields = pick_root(&profile_type, candidates)?;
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

/// The root stanza of one kind: the only parentless stanza, or else the one named after the kind.
fn pick_root(profile_type: &str, mut candidates: Vec<RootStanza>) -> Result<Vec<(String, String)>> {
    if candidates.len() == 1 {
        return Ok(candidates.remove(0).1);
    }
    let wanted = normalised(profile_type);
    let mut named: Vec<_> = candidates
        .into_iter()
        .filter(|(name, _)| normalised(name.rsplit('/').next().unwrap_or(name)) == wanted)
        .collect();
    ensure!(
        named.len() == 1,
        "more than one root profile for {profile_type} and {} named after the kind",
        if named.is_empty() { "none" } else { "several" }
    );
    Ok(named.remove(0).1)
}

/// A profile kind or name compared without case or punctuation (`fastL4` ~ `fastl4`, `clientssl` ~ `client-ssl`).
fn normalised(text: &str) -> String {
    text.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|ch| ch.to_ascii_lowercase())
        .collect()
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

#[cfg(test)]
mod tests {
    use super::read_profile_rows;

    #[test]
    fn root_is_the_parentless_stanza_named_after_its_kind() {
        let source = "ltm profile fastl4 /Common/fastL4 {\n    idle-timeout 300\n}\n\
                      ltm profile fastl4 /Common/security-fastL4 {\n    idle-timeout 600\n}\n\
                      ltm profile fastl4 /Common/derived {\n    defaults-from /Common/fastL4\n    idle-timeout 5\n}\n\
                      ltm profile client-ssl /Common/clientssl {\n    alert-timeout indefinite\n}\n";
        let rows = read_profile_rows(source).expect("import");
        let fastl4 = rows.get("FASTL4").expect("fastl4 root");
        assert_eq!(
            fastl4.fields,
            vec![("idle-timeout".to_owned(), "300".to_owned())]
        );
        assert!(rows.contains_key("CLIENTSSL"));
        assert_eq!(rows.len(), 2);
    }

    #[test]
    fn several_parentless_stanzas_without_a_kind_name_are_refused() {
        let source = "ltm profile tcp /Common/a {\n    idle-timeout 1\n}\n\
                      ltm profile tcp /Common/b {\n    idle-timeout 2\n}\n";
        let error = read_profile_rows(source)
            .err()
            .expect("refused")
            .to_string();
        assert!(
            error.contains("more than one root profile for tcp and none named after the kind"),
            "{error}"
        );
    }
}
