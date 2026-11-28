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

//! snit types and widgets and `itcl::class` recorded as classes.

#[test]
fn snit_method_body_suppresses_self_dispatch_and_implicit_vars() {
    // Inside a snit method, `$self`/`$component` dispatch and reads of
    // instance variables must not false-fire W307 (non-literal command),
    // W210 (read-before-set), or W211/W214 (unused).
    let src = "snit::widget mywidget {\n\
                   variable helper\n\
                   component inner\n\
                   method draw {} {\n\
                       $self configure -bg white\n\
                       $inner render\n\
                       $helper compute\n\
                       return $win\n\
                   }\n\
                   }";
    let r = crate::provider_fixtures::analyse(
        &format!("package require snit\n{src}"),
        "tcl8.6",
        &[crate::provider_fixtures::Provider::Snit],
    );
    for code in ["W210", "W211", "W214", "W307", "W308"] {
        assert!(
            !r.diagnostics.iter().any(|d| d.code.as_str() == code),
            "{code} must not fire in a snit method body: {:?}",
            r.diagnostics
        );
    }
}
