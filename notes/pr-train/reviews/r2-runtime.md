# r2-runtime review (2834, 2815, 2833, 2851, 2820, 2800, 2817, 2859, 2846, 2831)

Base origin/rust c15ee09e0. Code was read and C behaviour was checked with tclsh 8.4–9.1. Nothing was built.

## 2834 Store a NUL inside a value as C0 80 (#2344): MERGE
Values are converted at one point, the obj.rs boundary: `stored_form` when a rep is set and `restore_nuls` in `bytes_of`. `Tcl_NewStringObj` stays verbatim, as C's does. The WASM engine's `read_string` restores NULs too.
- I checked every direct reader of `(*obj).bytes` and `get_string` in runtime/rust. Only `budget::measured_bytes` sees the stored form, so it counts one extra byte per NUL. `cmd_info` representation also reads the rep directly, but `set_result_bytes` then restores it. No functional drift. nit.
- `string_append_inplace` now converts raw 00 to C0 80. When the piece comes from C via `Tcl_AppendToObj`, `Tcl_GetString` shows C0 80 where C would keep the raw 00. The value is the same. nit (unverified whether any C-API append routes here).

## 2815 Variable errors get C's stage-based error codes (#2342): MERGE-AFTER-FIX
`CmdError::variable(op, base, key, miss, lookup)` in tcl-cmd-core is the single owner, and the VM classifies the miss. I checked the code table against tclsh 8.4/8.5/8.6/9.0 for every row in r2v.tcl: LOOKUP VARNAME <base>, bare LOOKUP VARNAME for a slot, LOOKUP ELEMENT <key> (8.5+), READ VARNAME, and `array set` over a scalar giving WRITE ARRAY. All match. Release gating goes through the existing `release_error_code`.
- should-fix (perf, contradicts "success paths are unchanged"): `read_elem_traced_or_miss` (`rust/tcl-vm/src/interp.rs` ~9873) calls `self.selected_array(name)`, an extra `resolve_var_from` plus an arena lookup, before every element read. The same happens in `read_var_traced_or_miss` for `a(k)` spellings. It runs on the hot opcodes LOAD_ARRAY1/4, LOAD_ARRAY_STK and LOAD_STK (`exec.rs` ~3615, 3739, 3766). Fix: take the pre-trace snapshot only when a trace may fire (`var_trace_may_fire`); without one, the post-read state equals the pre-read state.
- Parity: runtime/rust still reports NONE for these codes. The three new vectors go into `runtime.skip`, and the PR records the gap. The shared tcl-cmd-core array path now builds its codes through `CmdError::variable`, but the codes it gives runtime/rust are unchanged (READ VARNAME, UNSET CONST).
- Merge note: the `read_for_incr` hunk (~12629) borders 2861's new `incr_by` insert (~12640). Expect a textual conflict. Semantically they compose: `incr_by` calls `read_for_incr`.

## 2833 One reader for every subcommand availability gate (#2315): MERGE-AFTER-FIX
`gate_profile` (catalogue profile by pointer-equal `find`, else the plain release profile) is now the single reader in both engines. The tk regression test sits in both runtimes. The docs (registry-consumer-contracts.md, shared-utility-contracts-rust.md) are updated.
- should-fix (untested behaviour change): string/dict/info/binary/encoding/file/package in the VM used to gate on `runtime_version().dialect_profile_name()`, the plain release. Under a vendor catalogue pin (f5-irules, cadence-eda-tcl, …) they now read the vendor registry's spec. A vendor store that lacks the command answers `None => table.to_vec()`, which admits the whole engine table where the plain release used to filter it. No test row covers a vendor pin for these ensembles. Only `trace` had a vendor row before. Add an iRules row, or confirm that the vendor specs carry the same subcommand gates.
- should-fix / question (VM only): the VM passes `command_surface_profile()`, which a host may broaden to a newer catalogue profile (`set_command_surface_profile` accepts any surface with `vm_runtime_version >=` the pin's). The ensemble gates then admit, for example, Tcl 9 `string insert`/`dict getdef` while the VM runs an 8.4 release. Before, the release name gated them. runtime/rust has no broadening, so the two engines differ here. Confirm this is intended.
- nit: non-catalogue projected profiles (`jim` via `analyser_profile`) now fall to the plain release profile for the namespace/trace gates, where before they used the projection. The pointer-equality-to-catalogue test is a proxy for "states its own surface". The environment's own point (tk excepted) would be the direct fact.

## 2851 Lookup guard domains move on the same namespace events in both engines (#2292): MERGE
The event lists now match, `GuardManager::observe_unknown_binding` lives in the shared tcl-runtime-api, and the same 11-row test runs in both engines. The docs are aligned.
- nit (unverified impact): only `::unknown`'s binding is observed. After `namespace unknown handler`, defining, renaming or deleting `handler` changes what a miss does but does not move UnknownHandling. That is the same class of event the PR fixes for `::unknown`.
- nit: runtime/rust moves the domains only on a namespace-creating `namespace eval`, while the VM moves them on every creation (`note_namespace_created`). The PR documents this asymmetry.

## 2820 tclvm: a thread worker stands on its parent's whole context pin (#2316): MERGE
`worker_vm` deduplicates the thread and pool worker setup, and the pin is captured at spawn.
- nit: `Vm::inherit_pin` is a one-line pass-through to `install_pin`. Make `install_pin` `pub(crate)` instead (`interp.rs` ~2002).
- nit: the pin is captured at spawn, but `command_surface_profile` is captured at `enable_threads`. If the parent re-pins after `enable_threads`, `worker_vm`'s `assert!(set_command_surface_profile(..))` can mix snapshots and panic. The CLI pins before `enable_threads` (`tcl-vm-cli/src/main.rs:238/267`), so this does not happen today. Capturing both at spawn would remove the risk.
- nit: the `#[cfg(test)] built` field on `Shared` is test instrumentation inside a production struct. Acceptable.

## 2800 Resolve upvar targets in the selected frame's variable context (#2311): MERGE
`upvar_target_at` → `classify`/`classify_at`, and `qualified_home` adds the 8.x alternate path, gated on the existing `ns_var_global_fallback`. I checked the alternate-path and `namespace eval` caller cases on tclsh: 8.4–8.6 give `glob`/`nsx`, 9.x give the error/`nsx`. Both match the PR. The holds Rc models C's `Var.refCount` and is released when the link cell drops.
- Parity note: the VM keeps the 8.x relative-qualified gap, which is filed separately. The new `qualified_var_release.rs` rows are runtime-only, so after this PR the two engines diverge on these 8.x rows. The runtime matches C.
- nit: `holds()` makes `namespace_var_exists` true for an undefined target that an alias holds. That matches C's `Tcl_FindNamespaceVar`, but it also changes `ns_scope_fallback`. Intended per the doc comment.

## 2817 Quote a parse error's command only as far as C's frame reaches (#2172): MERGE
One release rule, `TclVersion::parse_error_frame_end`, is used by the runtime, the 8.4 compile refusal and the VM fatal tail. The lexer `ParseFault` carries the innermost term. I checked on tclsh 8.6 and 9.0 that `set y "a"b` is quoted through `b` and that the errorCode stays NONE, so this does not interact with 2815's codes.
- Merge conflict with 2859 and 2849 in tcl-lexer: 2817 and 2859 both rewrite `scan_var_ref`, the `$name(` branch (`scan_array_index` → 2859's `scan_array_index_with_var_syntax`, 2817's `ParseFault` returns), and the `error_inside_unterminated` `$` arm (2859 changes `starts_var_ref` to four arguments, 2817 switches to `scan_var_ref_at`). The resolution is mechanical: keep both. Make sure `scan_var_ref_at` gets 2859's `var_syntax` selection, or 2817's fault re-scan will scan 8.4 names as ASCII and disagree with the decomposition about where a `$م(` index starts.
- nit: `tcl_registry::compile_84` hard-codes `TclVersion::V8_4.parse_error_frame_end`. That is correct, because the module is 8.4-only.

## 2859 Keep Tcl 8.4 variable names and literal dollars intact in minify (#2667): MERGE-AFTER-FIX
The new `VarSyntax::Tcl84` and `scan_var_name_end_tcl84` own the rule, and the lexer, expr lexer, word parts, index scan and minify share it. I checked tclsh 8.4 vs 8.5 under C.UTF-8: `$متغير`→`م`, `$Ł`, `$a‰`, `$a𐁁`→`a`, `$aĺ::b`→`a`. All match the unit table.
- should-fix: `cadence-eda-tcl` (`rust/tcl-dialect/src/profile.rs` ~478) uses `grammar: GRAMMAR_TCL84` and so silently inherits the 8.4 low-byte name rule. Its own comment says it is modelled as "8.4-safe" because of script style, not because the interpreter is 8.4. The PR holds F5 at `VarSyntax::Tcl` pending evidence. Cadence needs the same hold, or a justification.
- nit: `tcl-spectcl` `dialect_block` defaults a pack's missing `var_syntax` axis to `Tcl`. A pack forking from 8.4 therefore no longer reproduces `tcl8.4`'s grammar. The "reproduces an existing release → rejected" check and the pack-authoring docs should state this. Per AGENTS.md *SpecTcl parity*, check that the studio form and renderer list `tcl84`. Only the loader and the generated axes doc changed.
- nit: consumers test `== VarSyntax::Tcl84` in four places (`expr_lexer`, `ranges`, `word_parts` ×2) instead of a `VarSyntax` predicate, next to the existing `name_allows_high_bytes`/`has_expr_sugar` style.
- Merge: textual conflicts with 2817 (see above) and with 2849 in `ranges::scan_array_index` (~115).

## 2846 Resolve local slots from the escape analysis's own registry (#2167, #2179): MERGE
The two `build_default()`-memoised trait sets are removed, and `call_disables_slots` reads the call's own spec from the threaded registry. Blind entry points use the same tcl8.6 registry as the rest of their analysis.
- nit: the sweep compared every command each profile knows. Commands absent from a profile's registry but present in `build_default` (e.g. `tkwait`, Tk's `send` under a profile without Tk) now resolve as unknown and do not disable slots. Unknown commands already fall back elsewhere in escape analysis, and no product surface reaches the AOT slot plan (per the PR), so this is low risk.
- There is a near-duplicate trait union in `CommandRegistry::is_splice_safe`. That is fine.

## 2831 Stamp a tk compile with the tk environment (#2314): MERGE
`codegen::emitter::module_profile` (`unit_profile`) feeds both `ModuleAsm.profile` and the WASM manifest. `emit_profile` stays for the grammar. The bytecode cache deserializer already accepts `DialectProfile::tk()` by name (`tcl-bytecode/src/cache.rs:77`), so serialised tk modules round-trip. The VM test fails on base and passes with the change.

## Cohesion
- The 2815 error codes, 2833's availability gates and 2817's parse-error frames are coherent. A gate refusal keeps the shared `unknown_subcommand_message` code, which 2815 does not touch. Parse errors keep errorCode NONE (checked on 8.6 and 9.0), and 2815 does not touch them. 2815 changes only variable and interp-path errors.
- WASM/VM parity after the set:
  - 2833 and 2851 move both engines together, with the same test rows in each.
  - 2815 is VM-only. runtime/rust stays at NONE, with skip entries.
  - 2800 is runtime-only. The VM keeps the 8.x relative-qualified gap.
  - 2817 is in both.
  - 2834 is runtime/C-ABI only, by nature.
  - 2815 and 2800 therefore leave known one-sided gaps, filed in each PR.
- No duplicated helpers across the set. `gate_profile` (2833) already existed and is extended in place. `GuardManager::observe_unknown_binding` (2851) lives in the shared crate rather than in either runtime.
- Shared-file textual overlaps:
  - runtime/rust/src/interp.rs: 2800, 2817, 2834, 2851 and 2882 touch disjoint hunks.
  - tcl-vm interp.rs/command.rs: 2815 and 2861 adjoin at `read_for_incr`. 2833 and 2843 both edit `cmd_encoding` but at different hunks.
  - tcl-lexer: 2817 × 2859 conflict in `word_parts.rs`. 2859 × 2849 conflict in `ranges.rs`.

## Order
1. Independent, any order: 2831, 2846, 2820, 2834, 2851, 2800.
2. 2833, then 2815. There is no textual overlap, but landing the gate first keeps the cross_version tests stable.
3. 2815 and 2861 (other set): either order. Whichever lands second must re-resolve the `read_for_incr`/`incr_by` hunk.
4. Lexer: land 2817 before 2859, then rebase 2859 so that `scan_var_ref_at`/`parse_fault_at` honour `VarSyntax::Tcl84`. 2849 (other set) also needs a rebase over 2859's `ranges.rs` change.

## Structural commonalities (patterns built twice that should have one owner)

1. **Modified-UTF-8 NUL encoding (C0 80): 2834 vs the existing tcl-cshim (VM C door).**
   2834 adds `tcl_syntax::utf::stored_form` / `restore_nuls` for runtime/rust (`obj.rs`) and tcl-engine-wasm (`session::read_string`). The VM's C shim already has the same pair: `rust/tcl-cshim/src/obj.rs:146 encode_text` and `:160 decode_bytes`, which `ffi.rs:131 c_text` uses. The two are written differently: one checks with `windows(2)`, the other with `contains(&0xC0)`.
   - Owner: `tcl_syntax::utf::{stored_form, restore_nuls}`, the 2834 functions.
   - Follow-up: point tcl-cshim's `encode_text`/`decode_bytes` at them. The change is small and could be folded into 2834 as a second commit.

2. **Subcommand gate and ensemble release filter: 2833, implemented twice.**
   `gate_profile` and `release_subcommands`, with their memo cache and `SubcommandCacheEntry`, are copied line for line in `rust/tcl-vm/src/environment.rs` and `runtime/rust/src/environment.rs`. The only difference is the item type: `&'static str` in the VM, `&'static [u8]` in the runtime.
   - Owner: `tcl_registry::model` (next to `PinnedContext`/`runtime_context`). Use a `SubcommandGate` type with `gate_profile(surface, release)` and `release_subcommands<T: AsRef<[u8]>>(surface, release, command, table)`.
   - Both runtimes would then call one function. AGENTS.md parity then holds by construction, without two edited copies.
   - Follow-up. 2833 already keeps both copies identical.

3. **Guard-domain namespace events: 2851, implemented twice.**
   - Both runtimes have a private `synchronise_unknown_binding_guards`. The VM version is at `interp.rs` ~3249, the runtime version at ~2221; they differ only in how they look up `::unknown`.
   - Both runtimes sprinkle `invalidate_lookup_guards` / `invalidate_command_environment` across the namespace mutators. The event list lives only in doc comments, repeated in `guard.rs`, `rename-alias.md` and `registry-consumer-contracts.md`.
   - Owner: `tcl_runtime_api::guard::GuardManager`. Add a `NamespaceEvent` enum (Created, Deleted, Path, Export, Import, Forget, Unknown, InterpTopology) and an `on_namespace_event(ev)` that maps each event to the domains it moves. Also add a trait hook `UnknownBinding::unknown_generation(&self) -> Option<u64>` that `prepare` and `check` call, so the runtimes cannot forget to observe.
   - The asymmetry 2851 documents would then become an explicit match on the event enum.
   - Follow-up.

4. **Variable-error classification: 2815, VM-only.**
   - `CmdError::variable`, `VarOp`, `VarMiss` and `VarLookup` are shared in tcl-cmd-core.
   - The classification is not shared. `Vm::variable_miss`, `element_found`, `var_found`, `selected_array_miss`, `read_var_traced_or_miss` and `read_elem_traced_or_miss` sit in tcl-vm `interp.rs`.
   - runtime/rust would have to write its own copy to close the `runtime.skip` gap. tcl-cmd-core already holds generic store traits: `array.rs` dispatches over `ops`, and `var.rs` exists.
   - Owner: `tcl_cmd_core::var::classify_miss(ops: &impl VarStore, op, base, key) -> VarMiss`, plus a pre-trace `SelectedCell` snapshot type. Both runtimes would call these.
   - Release gating of the code already has one owner, `TclVersion::release_error_code`. Both engines' `err_with_code`/`error_with_code` call it, so nothing more is needed there.
   - Follow-up, when runtime/rust adopts #2342. Do it before anyone ports the VM logic by hand.

5. **Parse-fault term and frame: 2817, two derivations.**
   - There is one release rule, `TclVersion::parse_error_frame_end`.
   - The term is derived twice:
     - runtime/rust `parse::parse_error_term` re-lexes the command with `tcl_lexer::first_parse_cut` and matches on the message string;
     - the VM path (`compile_service::fatal_tail_frame`) takes the segmenter's `delimiter_offset` and checks it with `term_opens_the_named_construct`;
     - `compile_84::Script.fatal` threads a third `(start, msg, term)` tuple.
   - Owner: `tcl_lexer::ParseCut`, or the 2817 `ParseFault`. Give it `fn frame_end(&self, release, script_len) -> usize`, which validates the opener once. All three callers would consume a `ParseFault` instead of `(String, Option<usize>)` plus a message re-match.
   - Follow-up.

6. **Bare variable-name scanning and the var-syntax axis: 2859 (plus 2849).**
   - Name-end owners after 2859:
     - `tcl_core_types::naming::{scan_var_name_end, scan_var_name_end_with, scan_var_name_end_tcl84}`;
     - `tcl_lexer::ranges::bare_var_name_end`, the dispatcher;
     - minify's `parse_var_ref`/`tokenise_expr`, which now call it;
     - `expr_lexer`, which still has its own ASCII loop after the Tcl84 branch;
     - `word_parts::scan_var_ref`, which special-cases Tcl84 vs Tcl;
     - `starts_var_ref`'s separate Tcl84 check.
   - Index scanning: `scan_array_index` vs `scan_array_index_with_var_syntax` (2859), plus 2849's variant. The coordinator has already unified these.
   - Owner: `tcl_lexer::ranges` as the only public scanner. Add a `VarSyntax::bare_name_char_width(&[u8]) -> usize` method in tcl-dialect, or keep the width function in tcl-core-types and dispatch only through `bare_var_name_end`. Then `starts_var_ref`, the expr lexer and `scan_var_ref` stop comparing `== VarSyntax::Tcl84`.
   - Before merge for the 2849/2859 index-scanner unification, which is done on the integration branch. The rest is follow-up.

7. **"tk is special" profile selection: 2831 and 2833 encode it two ways.**
   - 2831 `codegen::emitter::module_profile` uses `DocumentEnvironment::unit_profile()`, which special-cases `is_tk()`.
   - 2833 `gate_profile` uses "catalogue pointer-equal `find`, else the release profile". That rule sends tk to the 8.6 release indirectly, because tk is not in the catalogue.
   - Both answer "which profile does the runtime behave as for this environment", from different facts.
   - Owner: `tcl_registry::model::ingress::DocumentEnvironment`. Add a `runtime_profile()` (or `gate_profile()`) next to `analyser_profile`/`unit_profile`, so both callers read the environment's own point.
   - Follow-up.

8. **Interpreter pin inheritance: 2820 vs child interps.**
   - 2820 adds `Vm::pinned_context` and `inherit_pin` (through `install_pin`) for thread and pool workers.
   - Child interps copy the pin directly (`interp.rs:4395 child.pin = self.pin.clone()`), skipping `install_pin`'s side effects.
   - Owner: a single `Vm::adopt_pin_of(&PinnedContext)` (`pub(crate)`) used by both.
   - Follow-up, small.

Not common, and fine as is: release error-code gating already has one owner (`TclVersion::release_error_code`, `sets_error_code`), and 2815 and 2817 both reuse `TclVersion` facts rather than adding new gates.
