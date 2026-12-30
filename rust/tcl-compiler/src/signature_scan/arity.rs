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

//! Canonical argument-count arity for a proc/method parameter list.
//!
//! Tcl's argument binding is strictly positional: a call's actual words
//! bind to formals left-to-right, and a formal's default is only used
//! when the actuals run out *at that position* — it is never "skipped
//! over" to reach a later required formal.  So a required parameter
//! positioned after a defaulted one does not lower the minimum arity by
//! the defaulted ones ahead of it; it *raises* the minimum to its own
//! position, since every position up to and including it must be
//! supplied.  Confirmed against real `tclsh` 9.0.4:
//! `proc opt {a {b 5} c} {}` accepts exactly 3 arguments always — `opt 1
//! 2` fails with `wrong # args` even though only `a` and `c` lack
//! defaults, because supplying a value for `c` requires also supplying
//! one for `b`.
//!
//! A trailing parameter literally named `args` collects every remaining
//! actual argument into a list and makes the arity unbounded above; any
//! default text written on that slot (`{args ignored}`) is parsed but
//! never consulted, since the slot is never "missing" — it is simply
//! empty when there is nothing left. `args` used anywhere but last is an
//! ordinary parameter name.

use tcl_registry::Arity;

use super::types::ParamDef;

/// Whether a parameter list ends in the formal literally named `args`,
/// which collects every argument past the others into one list.
#[must_use]
pub fn is_variadic(params: &[ParamDef]) -> bool {
    params
        .last()
        .is_some_and(|parameter| is_variadic_formal_name(&parameter.name))
}

/// Whether `name` is the formal that collects the arguments past the others.
#[must_use]
pub fn is_variadic_formal_name(name: &str) -> bool {
    name == "args"
}

/// Whether `name` is the variadic formal or its binding. Jim permits the
/// formal before other parameters and can bind the argument list to a
/// different name supplied in the formal's second field.
#[must_use]
pub fn is_variadic_binding(params: &[ParamDef], name: &str, jim_formals: bool) -> bool {
    if jim_formals {
        params.iter().any(|parameter| {
            is_variadic_formal_name(&parameter.name)
                && (parameter.name == name || parameter.default_value.as_deref() == Some(name))
        })
    } else {
        is_variadic_formal_name(name) && is_variadic(params)
    }
}

/// Compute a proc/method's declared `(min, max)` argument arity from its
/// parsed parameter list.
#[must_use]
pub fn arity_of(params: &[ParamDef]) -> Arity {
    let has_args = is_variadic(params);
    let counted = if has_args {
        &params[..params.len() - 1]
    } else {
        params
    };
    // The minimum is the 1-based position of the *last* required
    // (non-default) parameter — not a count of required parameters —
    // since every position up to it must be supplied positionally.
    let min = counted
        .iter()
        .rposition(|p| !p.has_default)
        .map_or(0, |i| i + 1);
    let min = u16::try_from(min).unwrap_or(Arity::UNLIMITED);
    let max = if has_args {
        Arity::UNLIMITED
    } else {
        u16::try_from(counted.len()).unwrap_or(Arity::UNLIMITED)
    };
    Arity::new(min, max)
}

/// [`arity_of`] under Jim's binding (`jim.c` `JimCallProcedure`):
/// required formals are filled first and defaulted ones take what is left,
/// wherever they sit, and an `args` formal at any position takes the rest.
#[must_use]
pub fn jim_arity_of(params: &[ParamDef]) -> Arity {
    let variadic = params.iter().any(|p| is_variadic_formal_name(&p.name));
    let fixed = params.iter().filter(|p| !is_variadic_formal_name(&p.name));
    let required = fixed.clone().filter(|p| !p.has_default).count();
    let min = u16::try_from(required).unwrap_or(Arity::UNLIMITED);
    let max = if variadic {
        Arity::UNLIMITED
    } else {
        u16::try_from(fixed.count()).unwrap_or(Arity::UNLIMITED)
    };
    Arity::new(min, max)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jim_binds_defaults_around_required_formals() {
        // jimsh 0.84: `proc p {{a 1} {b 2} c} {}` accepts 1 to 3 words,
        // and `proc q {a args b} {}` at least 2.
        let p = params(&[("a", Some("1")), ("b", Some("2")), ("c", None)]);
        assert_eq!(jim_arity_of(&p), Arity::new(1, 3));
        assert_eq!(arity_of(&p), Arity::new(3, 3));
        let q = params(&[("a", None), ("args", None), ("b", None)]);
        assert_eq!(jim_arity_of(&q), Arity::new(2, Arity::UNLIMITED));
    }

    fn params(specs: &[(&str, Option<&str>)]) -> Vec<ParamDef> {
        specs
            .iter()
            .map(|(name, default)| ParamDef {
                name: (*name).to_owned(),
                has_default: default.is_some(),
                default_value: default.map(str::to_owned),
            })
            .collect()
    }

    #[test]
    fn all_required_is_exact() {
        let p = params(&[("a", None), ("b", None)]);
        assert_eq!(arity_of(&p), Arity::new(2, 2));
    }

    #[test]
    fn required_after_default_forces_exact_full_count() {
        // proc opt {a {b 5} c} — tclsh 9.0.4: `opt 1`/`opt 1 2` both
        // fail wrong-#-args; only `opt 1 2 3` succeeds; `opt 1 2 3 4`
        // fails too. min == max == 3, not 2.
        let p = params(&[("a", None), ("b", Some("5")), ("c", None)]);
        assert_eq!(arity_of(&p), Arity::new(3, 3));
    }

    #[test]
    fn interleaved_defaults_required_last_forces_full_count() {
        // proc opt2 {{a 1} b {c 2} d} — tclsh 9.0.4: only exactly 4
        // arguments are ever accepted.
        let p = params(&[("a", Some("1")), ("b", None), ("c", Some("2")), ("d", None)]);
        assert_eq!(arity_of(&p), Arity::new(4, 4));
    }

    #[test]
    fn trailing_defaults_are_genuinely_optional() {
        // proc f {a {b 5}} — the last parameter is the defaulted one,
        // so 1 or 2 arguments are both valid.
        let p = params(&[("a", None), ("b", Some("5"))]);
        assert_eq!(arity_of(&p), Arity::new(1, 2));
    }

    #[test]
    fn args_only_is_unbounded_from_zero() {
        let p = params(&[("args", None)]);
        assert_eq!(arity_of(&p), Arity::new(0, Arity::UNLIMITED));
    }

    #[test]
    fn args_not_last_is_an_ordinary_required_name() {
        // proc f {args a b} — tclsh 9.0.4: exact arity 3.
        let p = params(&[("args", None), ("a", None), ("b", None)]);
        assert_eq!(arity_of(&p), Arity::new(3, 3));
    }

    #[test]
    fn trailing_args_default_is_ignored() {
        // proc f {a {args ignored}} — tclsh 9.0.4: `f 1` succeeds with
        // args bound to the empty list, not to "ignored".
        let p = params(&[("a", None), ("args", Some("ignored"))]);
        assert_eq!(arity_of(&p), Arity::new(1, Arity::UNLIMITED));
    }

    #[test]
    fn no_params_is_exact_zero() {
        assert_eq!(arity_of(&[]), Arity::new(0, 0));
    }
}
