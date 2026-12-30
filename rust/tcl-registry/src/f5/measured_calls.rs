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
//! Calls measured in one iRules context on one BIG-IP build: the
//! follow-up probes LOAD-2 (expression functions), STATE-7 (`RULE_INIT`)
//! and SCOPE-1 (GTM rules). A call, release or event outside the probes has
//! no answer here.

use super::evidence::BigIpBuild;

const MEASURED: BigIpBuild = BigIpBuild::MEASURED_21_1_0_1;

const RULE_INIT_WARNING: &str = "command is not valid in RULE_INIT (RULE_INIT)";

/// A call that BIG-IP accepts when it loads the rule and that fails when
/// `RULE_INIT` runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RuleInitFailure {
    command: &'static str,
    args: &'static [&'static str],
    /// The arguments that were braced in the measured source.
    braced: &'static [usize],
    /// What `mcpd` warned at load, if it did.
    pub load_warning: Option<&'static str>,
    /// The runtime error without its trace.
    pub error: &'static str,
}

const fn rule_init(
    command: &'static str,
    args: &'static [&'static str],
    braced: &'static [usize],
    load_warning: Option<&'static str>,
    error: &'static str,
) -> RuleInitFailure {
    RuleInitFailure {
        command,
        args,
        braced,
        load_warning,
        error,
    }
}

const RULE_INIT_FAILURES: &[RuleInitFailure] = &[
    rule_init(
        "HTTP::uri",
        &[],
        &[],
        Some(RULE_INIT_WARNING),
        "Invalid context",
    ),
    rule_init(
        "HTTP::status",
        &[],
        &[],
        Some(RULE_INIT_WARNING),
        "Invalid context",
    ),
    rule_init(
        "HTTP::respond",
        &["200", "content", "lab"],
        &[2],
        Some(RULE_INIT_WARNING),
        "Operation not supported",
    ),
    rule_init(
        "HTTP::collect",
        &["4"],
        &[],
        Some(RULE_INIT_WARNING),
        "Invalid context",
    ),
    rule_init("TCP::collect", &["4"], &[], None, "Operation not supported"),
    rule_init("TCP::payload", &[], &[], None, "Operation not supported"),
];

/// The measured failure of `command` with exactly `args` in `RULE_INIT`, and
/// the build it was measured on.
#[must_use]
pub fn rule_init_failure(
    release: &str,
    command: &str,
    args: &[&str],
    braced: &[usize],
) -> Option<(BigIpBuild, &'static RuleInitFailure)> {
    let found = RULE_INIT_FAILURES
        .iter()
        .find(|row| row.command == command && row.args == args && row.braced == braced)?;
    (release == MEASURED.release).then_some((MEASURED, found))
}

/// The build of the GTM probes, for a release and event they covered.
#[must_use]
pub fn gtm_build(release: &str, event: &str) -> Option<BigIpBuild> {
    (release == MEASURED.release && matches!(event, "DNS_REQUEST" | "LB_SELECTED"))
        .then_some(MEASURED)
}

/// Whether a call of the expression function `name` in an LTM rule failed on
/// some measured build. Without a target release this is reason enough not to
/// compute the call ahead of time.
#[must_use]
pub fn ltm_expression_function_can_fail(name: &str) -> bool {
    matches!(name, "sin" | "ceil" | "floor" | "sqrt" | "min" | "max")
}

/// The build on which an LTM rule loaded with a call of the expression
/// function `name` and failed when it evaluated the call.
#[must_use]
pub fn ltm_expression_function_failure(release: &str, name: &str) -> Option<BigIpBuild> {
    (release == MEASURED.release && ltm_expression_function_can_fail(name)).then_some(MEASURED)
}

/// The build that refused to load an LTM rule with a call of a function that
/// Tcl does not have. It loaded the call inside `catch`, which then failed.
#[must_use]
pub fn ltm_unknown_expression_function_build(release: &str) -> Option<BigIpBuild> {
    (release == MEASURED.release).then_some(MEASURED)
}

/// [`ltm_expression_function_failure`] for a GTM rule in `event`.
#[must_use]
pub fn gtm_expression_function_failure(
    release: &str,
    event: &str,
    name: &str,
) -> Option<BigIpBuild> {
    gtm_build(release, event).filter(|_| matches!(name, "sin" | "set"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rule_init_failure_needs_the_measured_release_and_form() {
        let find = |release, args: &[&str], braced: &[usize]| {
            rule_init_failure(release, "HTTP::respond", args, braced)
        };
        let args = ["200", "content", "lab"];
        assert!(find("21.1.0.1", &args, &[2]).is_some());
        assert!(find("21.1.0.1", &args, &[]).is_none());
        assert!(find("21.1.0.1", &["200", "content", "other"], &[2]).is_none());
        assert!(find("17.1.0", &args, &[2]).is_none());
    }

    #[test]
    fn expression_functions_are_measured_per_module() {
        assert!(ltm_expression_function_failure("21.1.0.1", "ceil").is_some());
        assert!(ltm_expression_function_failure("21.1.0.1", "abs").is_none());
        assert!(ltm_expression_function_failure("21.1.0", "ceil").is_none());
        let gtm = |event, name| gtm_expression_function_failure("21.1.0.1", event, name);
        assert!(gtm("DNS_REQUEST", "sin").is_some());
        assert!(gtm("DNS_REQUEST", "ceil").is_none());
        assert!(gtm("HTTP_REQUEST", "sin").is_none());
    }
}
