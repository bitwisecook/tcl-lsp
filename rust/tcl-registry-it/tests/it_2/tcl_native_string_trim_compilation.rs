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

use tcl_registry::native_string_trim_compilation::NativeStringTrimOperation;

#[test]
fn actual_trim_registration_keeps_jim_and_missing_engine_hooks_separate() {
    super::install_surfaces();
    use tcl_native_model::InvocationDialect;
    use tcl_registry::model::ingress::resolve_environment;
    for engine in ["tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let environment = resolve_environment(engine);
        let profile = environment.unit_profile();
        let registry = tcl_registry::model::ingress::static_context_for_profile(profile).commands();
        let dialect = InvocationDialect::of_profile(profile);
        for operation in [
            NativeStringTrimOperation::Both,
            NativeStringTrimOperation::Left,
            NativeStringTrimOperation::Right,
        ] {
            let spec = registry
                .native_compilation_for_registration(operation.lookup().slot, dialect)
                .expect("actual stock private trim registration");
            assert_eq!(
                spec.compiler_hook_presence(dialect),
                Some(engine != "tcl8.5")
            );
            assert_eq!(
                spec.compiler_hook_presence(InvocationDialect::of_profile(
                    resolve_environment("jim").unit_profile()
                )),
                Some(false)
            );
        }
    }
}
