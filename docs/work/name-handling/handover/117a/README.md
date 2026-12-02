# Item 117a: the rest of `tcl-native-model`

**[in progress]** Status, 2 December 2026: survey done; packages below.

The first part landed on 27 November 2026 (see the design's
[as built](../../../../design/registry/registry-split/117-native-model.md#as-built-117a-first-part-27-november-2026)).
This pass finishes the compile vocabulary and the coupled modules.

Done when:

- `rg 'tcl_registry::native_' rust/tcl-vm runtime/rust` returns zero sites;
- `cargo tree -p tcl-native-model` contains no `tcl-registry`.

## Survey, 2 December 2026 (base `5d1d52f97e`)

`rg 'tcl_registry::native_' rust/tcl-vm runtime/rust`: 535 matching lines
in 181 files (the first part's count of 496 was taken before item 264's
surface moves and the lint fixes). By module, most named first:

| Module | Lines | Group |
|---|---|---|
| `native_procedure` | 63 | coupled runtime |
| `native_package` | 46 | coupled runtime |
| `native_compilation` | 40 | compile vocabulary |
| `native_scripted_distribution` | 37 | coupled runtime |
| `native_expression_program` | 35 | compile recipe |
| `native_dictionary` | 34 | coupled runtime |
| `native_jim_info` | 30 | spec-reading (installed `info` hooks) |
| `native_rmw` | 26 | coupled runtime |
| `native_compiler_word_projection` | 21 | compile vocabulary |
| `native_tcloo_info` | 17 | coupled runtime |
| 39 `*_compilation`, `native_instruction_plan`, `native_control_instructions` | 136 | compile recipes |
| the remaining 11 runtime modules | 50 | runtime model |

`native_jim_info`, `native_jim_exists`, `native_channel_options` and
`native_exec_options` were missing from `native-model.tsv`; they are added.

## Work packages

Each package moves its modules (or their runtime halves) into
`tcl-native-model`, rewrites the engine and core users, updates the ledger,
and is pushed on its own.

| Package | Modules | State |
|---|---|---|
| P1 runtime leaves | `native_event` and `native_jim_exists` whole; `native_vwait`, `native_list_assignment` and `native_tcloo_bootstrap` split (`DefinitionReceiver` moved down with them); `native_test_provider`, `native_handler_path` and `native_argument_role_hook` stay as spec vocabulary | done: 535 → 507 |
| P2 compile vocabulary | the types of `native_compilation` (`NativeCompilationSpec`, `NativeCompilationGrammar`, `NativeBodyCompilation`, `SuccessfulHandlerSpec`, the context, mode, frame and failure enums), `native_compiler_words`, `native_compiler_word_projection`, `native_control_compilation`, `native_lowering`'s `NativeLowering`/`CellUpdate`; the selectors over specs and `InvocationWords` stay in the core | pending |
| P3 compile recipes | the 39 `*_compilation` modules, `native_instruction_plan`, `native_control_instructions`, `native_expression_program`, `native_selected_worker` | pending |
| P4 coupled runtime | `native_procedure`, `native_package`, `native_scripted_distribution`, `native_dictionary`, `native_rmw`, `native_stock_list`, `native_result`, `native_numeric_conversion`, `native_tcloo_info`, `native_tcloo_registration`, `native_try` | pending |
| P5 spec readers the engines call | `native_jim_info`, `native_channel_options`, `native_exec_options`, the core halves of `native_ensemble` and `native_command_literal`: invert, so the engine passes the spec data it reads through the registry's generic API | pending |
| P6 records | ledger, the 94 manifest rows, `xtask` paths naming `native_*`, `project-layout.md` rule 3, the design's as-built | pending |

## Coordination

Item 264's close-out (P13) removes `rust/tcl-registry/src/commands/` and the
test-only fallback underneath this work. A module entangled with
`commands/` is recorded here and skipped; the surface crates,
`tcl-catalogue` and the install path are not edited.

## Checks per package

`cargo fmt --check`; `cargo check --all-targets` on `tcl-native-model`,
`tcl-registry`, `tcl-vm`, and `runtime/rust` (its own workspace;
libtommath is present at `tmp/tcl9.0.4/libtommath`, which `build.rs` finds).
