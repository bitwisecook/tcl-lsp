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

//! The compiler's dialect-name ingress — a thin delegation to the shared
//! seam in [`tcl_registry::model::ingress`].
//!
//! The implementation lives in the registry model so `tcl-lsp-core`,
//! `tcl-lsp-db`, and `tcl-lsp-server` resolve names through the *same* seam
//! through the same owner. The re-exports share its canonical-name, editor-ID,
//! Tk-package and unknown-input resolution rules.

use std::sync::{Mutex, OnceLock};

#[doc(hidden)]
pub use tcl_registry::model::ingress::{
    DocumentEnvironment, context_for_profile, irules_context, resolve_environment,
};

/// The compiler convenience driver's native target contract. An explicitly
/// execution release takes precedence. An exact environment-owned profile can
/// select its separately declared execution default. An unprofiled catalogue
/// selects the compiler's documented Tcl 9.0 target;
/// this choice is made by the driver, never inferred by the source interpreter.
#[doc(hidden)]
#[must_use]
pub fn authoring_invocation_dialect(
    registry: tcl_registry::facts::FactView<'_>,
    profile: Option<&tcl_dialect::DialectProfile>,
    config: tcl_lexer::LexerConfig,
) -> tcl_native_model::InvocationDialect {
    let mut dialect = profile.or_else(|| registry.profile()).map_or_else(
        || tcl_native_model::InvocationDialect::for_version(tcl_dialect::TclVersion::V9_0),
        |profile| {
            let selected = tcl_native_model::InvocationDialect::of_profile(profile);
            if selected.core_point.is_some() || selected.tcl_version.is_some() {
                return selected;
            }
            tcl_registry::model::ingress::default_execution_point_for_profile(profile)
                .map_or(selected, tcl_native_model::InvocationDialect::of_point)
        },
    );
    dialect.lexer_grammar = config.grammar_over(dialect.lexer_grammar);
    dialect.word_values =
        tcl_syntax::word_rules::WordValueRules::from_grammar(&dialect.lexer_grammar);
    dialect
}

/// A source document is evaluated as a file: native command selection is late.
/// Bytecode and procedure drivers must supply their own explicit compilation entry.
#[doc(hidden)]
#[must_use]
pub const fn authoring_native_compilation()
-> tcl_registry::native_compilation::NativeCompilationContext {
    use tcl_registry::native_compilation::{
        NativeCompilationContext, NativeCompilationFrame, NativeCompilationMode,
    };
    NativeCompilationContext {
        mode: NativeCompilationMode::Direct,
        frame: NativeCompilationFrame::ScriptCode,
        loop_depth: 0,
        catch_depth: Some(0),
    }
}

/// Resolve the exact requested analysis generation. A missing supplied overlay
/// remains unavailable; its pack key never selects the un-overlaid generation.
pub(crate) fn analysis_registry(
    environment: &DocumentEnvironment,
    keyed: &tcl_registry::model::KeyedVersions,
    overlay: u64,
) -> Result<std::sync::Arc<tcl_registry::model::ContextRegistry>, tcl_registry::model::OverlayMiss>
{
    environment.context_registry(keyed, overlay)
}

/// Intern `name` as a `&'static str` — transitional plumbing for the
/// version-gate axis, whose `Package` arm predates the model's
/// `Arc<str>` package names. Bounded by the compiled placement
/// vocabulary (each distinct name leaks once). Compiler-local: it is not a
/// dialect ingress, so it stays out of the shared seam.
#[must_use]
pub(crate) fn interned_package_name(name: &str) -> &'static str {
    static CELL: OnceLock<Mutex<Vec<&'static str>>> = OnceLock::new();
    let interned = CELL.get_or_init(|| Mutex::new(Vec::new()));
    let mut guard = interned.lock().expect("package-name intern mutex");
    if let Some(&existing) = guard.iter().find(|&&existing| existing == name) {
        return existing;
    }
    let leaked: &'static str = Box::leak(name.to_owned().into_boxed_str());
    guard.push(leaked);
    leaked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn package_names_intern_stably() {
        let first = interned_package_name("f5-irules-cmds");
        let second = interned_package_name("f5-irules-cmds");
        assert!(std::ptr::eq(first, second));
        assert_eq!(first, "f5-irules-cmds");
    }
}
