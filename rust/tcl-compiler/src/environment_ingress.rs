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
pub fn authoring_invocation_dialect(
    registry: &tcl_registry::CommandRegistry,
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

/// Capture the real interpreter's original command and fixed-math entry.
/// This attests registration only: it grants no literal-pool object class,
/// operand effects or successful execution of the fixture being analysed.
#[cfg(test)]
pub(crate) fn captured_native_entry(
    profile: &'static tcl_dialect::DialectProfile,
) -> CapturedNativeEntry {
    let (owner, entry) = captured_native_entry_with_owner(profile);
    CapturedNativeEntry { entry, owner }
}

/// The independently captured entry and its actual interpreter lifetime.
/// Entry clones remain weak observations; this holder grants no Native purpose.
#[cfg(test)]
pub(crate) struct CapturedNativeEntry {
    entry: tcl_runtime_api::NativeCompilationEntry,
    owner: tcl_vm::Vm,
}

#[cfg(test)]
impl CapturedNativeEntry {
    pub(crate) fn as_entry(&self) -> &tcl_runtime_api::NativeCompilationEntry {
        &self.entry
    }

    pub(crate) fn retain<T>(self, value: T) -> RetainedNativeFixture<T> {
        RetainedNativeFixture::new(value, self.owner)
    }
}

#[cfg(test)]
impl std::ops::Deref for CapturedNativeEntry {
    type Target = tcl_runtime_api::NativeCompilationEntry;
    fn deref(&self) -> &Self::Target {
        &self.entry
    }
}

#[cfg(test)]
impl std::ops::DerefMut for CapturedNativeEntry {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.entry
    }
}

/// Keep the original interpreter alive when a test consumes a weak observation.
/// Command snapshots alone deliberately retain no registration-world owner.
#[cfg(test)]
pub(crate) fn captured_native_entry_with_owner(
    profile: &'static tcl_dialect::DialectProfile,
) -> (tcl_vm::Vm, tcl_runtime_api::NativeCompilationEntry) {
    captured_native_entry_with_owner_using(profile, |_| {})
}

/// The same capture worker after actual public command setup. The entry is
/// captured from its real owner; no command row or trace flag is manufactured.
#[cfg(test)]
pub(crate) fn captured_native_entry_with_owner_using(
    profile: &'static tcl_dialect::DialectProfile,
    setup: impl FnOnce(&mut tcl_vm::Vm),
) -> (tcl_vm::Vm, tcl_runtime_api::NativeCompilationEntry) {
    captured_native_entry_with_request(profile, setup, |vm| {
        assert!(vm.try_compile_function("set entry_probe 1").is_err());
    })
}

#[cfg(test)]
fn captured_native_entry_with_request(
    profile: &'static tcl_dialect::DialectProfile,
    setup: impl FnOnce(&mut tcl_vm::Vm),
    request: impl FnOnce(&mut tcl_vm::Vm),
) -> (tcl_vm::Vm, tcl_runtime_api::NativeCompilationEntry) {
    use std::cell::RefCell;
    use std::rc::Rc;

    struct Capture(Rc<RefCell<Option<tcl_runtime_api::NativeCompilationEntry>>>);
    impl tcl_runtime_api::CompileService for Capture {
        type Module = tcl_bytecode::ModuleAsm;
        fn compile_script_bytes_with_entry(
            &self,
            _: tcl_runtime_api::ScriptCompileTargetBytes<'_>,
            _: &'static tcl_dialect::DialectProfile,
            entry: &tcl_runtime_api::NativeCompilationEntry,
        ) -> Result<Self::Module, tcl_runtime_api::CompileError> {
            *self.0.borrow_mut() = Some(entry.clone());
            self.compile("")
        }
        fn compile_procedure_bytes_with_entry(
            &self,
            _: tcl_runtime_api::ProcedureCompileTargetBytes<'_>,
            _: &'static tcl_dialect::DialectProfile,
            entry: &tcl_runtime_api::NativeCompilationEntry,
            _: tcl_runtime_api::ProcedureDispatch,
        ) -> Result<Self::Module, tcl_runtime_api::CompileError> {
            *self.0.borrow_mut() = Some(entry.clone());
            self.compile("")
        }
        fn script_command_plan_bytes_with_entry(
            &self,
            source: &tcl_runtime_api::SourceImage,
            _: &'static tcl_dialect::DialectProfile,
            _: &tcl_runtime_api::NativeCompilationEntry,
        ) -> Result<tcl_runtime_api::ScriptCommandPlan, tcl_runtime_api::CompileError> {
            Ok(tcl_runtime_api::ScriptCommandPlan::complete(source.len()))
        }

        fn compile(&self, _: &str) -> Result<Self::Module, tcl_runtime_api::CompileError> {
            Err(tcl_runtime_api::CompileError::Unsupported(
                "entry capture only".into(),
            ))
        }

        fn compile_script_with_entry(
            &self,
            _: tcl_runtime_api::ScriptCompileTarget<'_>,
            _: &'static tcl_dialect::DialectProfile,
            entry: &tcl_runtime_api::NativeCompilationEntry,
        ) -> Result<Self::Module, tcl_runtime_api::CompileError> {
            *self.0.borrow_mut() = Some(entry.clone());
            self.compile("")
        }
    }

    let captured = Rc::new(RefCell::new(None));
    let mut vm = tcl_vm::Vm::with_native_core(
        Box::new(std::io::sink()),
        Rc::new(tcl_vm::host_native::NativeHost::new()),
        profile,
        tcl_registry::special_vars::NativeBootstrapInputs {
            package_path: Vec::new(),
            default_library: None,
        },
    )
    .expect("authentic native registration before entry capture");
    setup(&mut vm);
    vm.set_compiler(Box::new(Capture(Rc::clone(&captured))));
    request(&mut vm);
    let entry = captured
        .borrow_mut()
        .take()
        .expect("actual interpreter compilation entry");
    (vm, entry)
}

/// Test value retires before its actual interpreter, which stays live through
/// every subsequent query. This does not strengthen any registration observation.
#[cfg(test)]
pub(crate) struct RetainedNativeFixture<T> {
    value: T,
    _owner: tcl_vm::Vm,
}

#[cfg(test)]
impl<T> RetainedNativeFixture<T> {
    pub(crate) fn new(value: T, owner: tcl_vm::Vm) -> Self {
        Self {
            value,
            _owner: owner,
        }
    }
}

#[cfg(test)]
impl<T> std::ops::Deref for RetainedNativeFixture<T> {
    type Target = T;
    fn deref(&self) -> &Self::Target {
        &self.value
    }
}

#[cfg(test)]
impl<T> std::ops::DerefMut for RetainedNativeFixture<T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.value
    }
}

#[cfg(test)]
pub(crate) type RetainedNativeUnit =
    RetainedNativeFixture<crate::compilation_unit::CompilationUnit>;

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
