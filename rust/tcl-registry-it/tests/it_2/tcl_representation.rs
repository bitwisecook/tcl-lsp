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

use tcl_registry::representation::*;

#[test]
fn numeric_conversion_effects_require_the_authored_original_layout() {
    use tcl_native_model::InvocationDialect;
    use tcl_registry::{InvocationArguments, InvocationWord, InvocationWords};
    super::install_surfaces();
    let operands = [InvocationWord::Dynamic];
    for environment in ["tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let context = tcl_registry::model::ingress::static_context_for(environment);
        let dialect = InvocationDialect::of_profile(context.commands().profile().unwrap());
        let words =
            InvocationWords::structured(InvocationWord::Literal("::tcl::mathfunc::sin"), &operands)
                .with_dialect(dialect);
        let facts = context
            .commands()
            .resolve_structured_invocation(words, dialect.authoring_query())
            .resolved()
            .unwrap()
            .facts();
        assert_eq!(
            facts.numeric_object_conversion_arguments(words.arguments()),
            Some(vec![0])
        );
        assert!(facts.native_result.is_none());
        let mut conflict = dialect;
        conflict.core_point = Some(tcl_dialect::model::DialectPoint::canonical(
            tcl_dialect::model::Release::JIM_0_84,
        ));
        assert!(
            facts
                .numeric_object_conversion_arguments(
                    InvocationArguments::structured(&operands).with_dialect(conflict),
                )
                .is_none()
        );
        assert!(
            facts
                .numeric_object_conversion_arguments(InvocationArguments::structured(&operands))
                .is_none()
        );
        let expanded = [InvocationWord::Expanded];
        assert!(
            facts
                .numeric_object_conversion_arguments(
                    InvocationArguments::structured(&expanded).with_dialect(dialect)
                )
                .is_none()
        );
        let mut unrelated = facts.clone();
        unrelated.representation_effect = RepresentationEffect::None;
        assert!(
            unrelated
                .numeric_object_conversion_arguments(words.arguments())
                .is_none()
        );
    }
}
