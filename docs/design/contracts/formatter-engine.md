# Formatter engine contracts

How Tcl source is reformatted, and the rules that keep the output stable
between runs and consistent with what the parser and the language features
expect of it.

Formatting is an engine + config pipeline in `tcl-lsp-core`, surfaced through
the LSP formatting handlers, the `tcl fmt` CLI verb, and the MCP tools.
`format_tcl(source, config, registry)` is a **pure function**: source in,
formatted source out. It parses the source into commands, identifies
body / expr / param-list arguments **through the registry** (never a
command-name list in the formatter), recursively formats bodies, and
reconstructs the output — K&R braces, blank-line policy, comment
normalisation, switch bodies, long-line backslash splitting, and `&&`/`||`
expression wrapping.

Document-wide command-identity facts (what a head word actually binds to, after
`rename` / `interp alias`) are computed once per file and threaded through, so
the formatter's registry lookups agree with the analyser's.

## Decision rules / contracts

1. **Formatting is idempotent.** `format_tcl(format_tcl(x)) == format_tcl(x)`,
   including for structurally malformed input — an unbalanced `{`, `[`, or `"`
   must reach a stable shape rather than being reshaped into a guess and
   growing by a delimiter on every pass. The engine's own tests
   (`malformed_clauses_stay_stable_and_idempotent`,
   `param_list_shapes_round_trip_and_are_idempotent`) assert exactly this.
2. Formatting preserves parseability and command semantics. A rewrite that
   changes what the script does is a defect regardless of how it looks.
3. Body / expr / param-list classification is registry-driven (`ArgRole`,
   `Traits`). A new construct is formatted by declaring it in the registry, not
   by adding a branch to the engine.
4. Recursion into nested bodies is depth-capped (`MAX_FORMAT_DEPTH`, 128).
   The crate is consumed both from binaries that format on a generously-sized
   dedicated thread and, through `bigip-query-wasm`, from a WASM host whose
   stack budget this crate does not control, so the cap is set to be safe on a
   small ambient stack. The minifier carries the same discipline with its own
   cap.
5. A new formatting option requires config wiring plus regression coverage.
   Settings are declared once on `FormatterConfig` and code-generated into the
   editor extensions by `cargo xtask gen-editor-settings`. `formatting::options`
   holds one row per field: its two spellings, its values, and where a comment
   may set it. The server, the INI reader, the CLI, the MCP tool and the
   formatting comments all read options through that table, and its tests fail
   to compile when a field has no row.
6. The formatter never rewrites an *existing* docstring. Docstring generation
   is an explicit code action — see
   [docstring-handling.md](docstring-handling.md).
7. **The dialect reaches the formatter as one resolved profile.**
   `FormatterConfig::profile` (a `&'static DialectProfile`) is the single
   dialect fact; the three the engine needs are derived accessors on it —
   `lexer_config()` (the grammar it tokenises with, including the iRules `}{`
   ghost separator and whether `{*}` expands), `dialect_query()` (the
   surface point that filters per-release rewrite candidates), and
   `target_range()` (the forward range a rewrite must stay correct across).
   Callers build the config with `FormatterConfig::for_profile` /
   `for_dialect`, never by setting the derived facts, so a caller cannot set a
   strict subset and format an iRule with a modern-Tcl lexer (issue #1465).
   The default profile is the permissive modern-Tcl one. The only independent
   knob is `target_range_override`, for a document that must also keep working
   on a release *older* than its own profile.

8. **A formatting comment outranks every setting.** `file_config` adds the
   `# tcl-lsp: format` comments before the first command to the caller's config.
   `format-begin` and `format-end` change it from command to command inside one
   script, and the bodies of a command inherit it. Only the comments that the
   engine itself sees between commands count, so text in a string or a braced
   list never does. Every caller that needs an option outside `format_tcl` (the
   line ending of a code action, a generated docstring) asks `file_config` or
   `config_at`, never the settings alone.

9. **Alignment works on finished lines and moves only blanks.** `layout_script`
   hands each one-line command, comment and directive to a `Sheet`. At a blank
   line, a directive or a command over several lines, the sheet cuts its rows
   into cells at the separators that the tokeniser gives, never at blanks it
   finds itself. The columns are judged on where the cells stood in the
   **source**, and placed on the laid-out text.
   - The layout is repeated until nothing moves, at most `MAX_ROUNDS` times, so
     that the finished text gives itself again. A table that doesn't settle is
     laid out without padding. Only that table, not the file.
   - With `alignment=collapse` none of this runs.
   - Cells are measured in screen columns (`unicode-width`), the line limit in
     bytes, as everywhere else in the engine.
   - `range_formatting` grows a selection over the rows next to it, because one
     row can move the others.

10. **A line that has to be split loses its padding first.** Blanks inside
    `[…]` otherwise stay as written. The places where a line is split depend on
    its width, so padding left in it would move them on the next run.

## File-path anchors

- `rust/tcl-lsp-core/src/formatting/engine.rs` — `format_tcl` and its machinery.
- `rust/tcl-lsp-core/src/formatting/config.rs` — `FormatterConfig` and every
  setting.
- `rust/tcl-lsp-core/src/formatting/options.rs` — the table of options.
- `rust/tcl-lsp-core/src/formatting/directives.rs` — the formatting comments.
- `rust/tcl-lsp-core/src/formatting/alignment.rs` — finding and placing columns.
- `rust/tcl-lsp-core/src/formatting/alignment/rows.rs` — cutting lines into rows.
- `rust/tcl-lsp-core/src/formatting/keywords.rs` — the keyword-canonicalisation
  rewrites (themselves idempotent).
- `rust/tcl-lsp-core/src/formatting/docstring.rs` — docstring parse/render.
- `rust/tcl-lsp-core/src/minify.rs` — the minifier, which shares the
  registry-driven body classification.
- `rust/tcl-syntax/src/format.rs` — value-level formatting primitives.

## Failure modes

- Non-idempotent rewrites that keep changing on repeated format operations.
- Body / expr boundary misclassification causing a semantic change.
- Option-specific regressions from missing config propagation.
- Unbounded recursion on deeply nested bodies (guarded by the depth cap).

## Discoverability

- [Design doc index](../README.md)
- [LSP feature providers](lsp-feature-providers.md)
- [parsing contracts](parsing.md)
