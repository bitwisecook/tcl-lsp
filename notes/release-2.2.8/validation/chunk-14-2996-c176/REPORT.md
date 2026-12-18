# chunk-14 #2996 C176 (PR #3150, rust 4409034e) validation: PASS

1. `git diff --stat a43ece5f 4409034e`: 3 files, 149 insertions, 0 deletions: top_level_e2e.rs (+28), variable_reference_words.{tcl,expect}. Tests/data only.
2. Ran the .tcl with ~/.local/bin/tclsh{8.4,8.5,8.6,9.0,9.1} as file and on stdin, in the `==== V mode ====` layout; `diff` against .expect: identical.
3. `cargo test -p tcl-vm --test tclsh_parity_e2e`: 2 passed (runs every vector; includes variable_reference_words on all releases, file+stdin, VM and tclsh). `cargo test -p tcl-vm-cli --test top_level_e2e a_braced_or_escaped_name_before_a_paren_is_not_an_element`: 1 passed.
4. Mutation: in tcl-compiler/src/codegen/cmd_subst.rs `emit_cmd_word`, replaced the `whole_var_ref(...)` condition with `is_bare_var_name(&word[1..]) || (!rest.is_empty() && split_array_ref(rest).is_some())` (pre-#2900 guard). Both tests FAILED (8.4 file: `can't read "{n}(z)": no such variable`). File restored from copy (sha256 a6a297b2... identical), `git status --short` empty. tclvm rebuilt afterwards from the restored source. target/debug/tcl and tcl-lsp-server untouched (mtime unchanged).
5. Extra shapes (/tmp scratchpad x.tcl, 28 lines): subst of `${n}(z)` and `$n\(z)`, eval, expr strings, `$::n\(z)`, `${::n}(z)`, `[set ${n}(z) 1]`, nested list/string cat, `${n}(z)(y)`, `$a(z)(y)`, `${n}\(z\)`, proc with upvar #0, format, string map, dict create, `${n}(\$k)`. tclvm --tcl-version V vs tclsh V for 8.4/8.5/8.6/9.0/9.1: byte-identical output, no mismatches.

Disk stayed above 16G free.
