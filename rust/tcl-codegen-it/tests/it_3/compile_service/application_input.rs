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

use super::*;

#[test]
fn only_the_admitted_root_script_compiles() {
    crate::install_surfaces();
    let profile = tcl_dialect::DialectProfile::find("tcl9.1").unwrap();
    let service = ApplicationInputCompileService::new(
        profile,
        Arc::new(CommandRegistry::build_default().project_for_profile(profile)),
        "puts 5",
    );
    assert!(service.compile("puts 5").is_err());
    assert!(service.compile_for_profile("puts 5", profile).is_err());
    assert!(service.compile_traced("puts 5").is_err());
    assert!(
        service
            .script_command_plan_for_profile("puts 5", profile)
            .is_err()
    );
    let entry = crate::test_support::captured_native_entry(profile);
    let root = tcl_runtime_api::ByteNamespacePath::root();
    for (source, admitted) in [("puts 5", true), ("puts 6", false)] {
        let image = SourceImage::native(source.as_bytes());
        assert_eq!(
            service
                .compile_plain_script_bytes_with_entry(
                    ScriptCompileTargetBytes {
                        source: &image,
                        namespace: &root,
                    },
                    profile,
                    &entry,
                )
                .is_ok(),
            admitted,
            "{source}"
        );
        assert!(
            service
                .compile_script_bytes_with_entry(
                    ScriptCompileTargetBytes {
                        source: &image,
                        namespace: &root,
                    },
                    profile,
                    &entry,
                )
                .is_err()
        );
    }
}
