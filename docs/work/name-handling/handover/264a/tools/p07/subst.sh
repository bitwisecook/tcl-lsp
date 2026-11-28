#!/bin/bash
cd /home/user/tcl-lsp/rust/tcl-compiler-it/tests/${1:-p07_draft}/unit_p07
find . -name '*.rs' ! -name mod.rs | xargs sed -i -E \
 -e 's/tcl_compiler::environment_ingress::(captured_native_entry_with_owner_using|captured_native_entry_with_owner|captured_native_entry|CapturedNativeEntry|RetainedNativeFixture|RetainedNativeUnit)\b/crate::unit_support::native_entry::\1/g' \
 -e 's/tcl_compiler::provider_fixtures::/crate::unit_support::provider_fixtures::/g'
