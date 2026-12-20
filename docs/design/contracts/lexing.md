# Lexing contracts — token and range fidelity

What the lexer guarantees about token geometry, and why everything above it
inherits those guarantees rather than recomputing them. `rust/tcl-lexer` is
the positional source of truth for segmentation, recovery, semantic analysis,
and every diagnostic range in the stack; nothing above it re-derives a word's
geometry, so escape handling, substitutions, and nested constructs decide
where a highlight lands.

A `Token` carries only a `Span`; its text, line, and column are resolved on
demand through a `SourceMap`. That is why the range accessors take a
`&SourceMap` — they recover a word's source geometry rather than caching a
denormalised copy of it.

## Decision rules / contracts

1. Every emitted token carries an accurate start and end offset.
2. Nested constructs (braces, brackets, quotes) preserve stack-safe token
   emission.
3. A change to lexer behaviour requires downstream range regression checks —
   ranges are consumed by diagnostics, code actions, semantic tokens, and the
   refactoring engine.
4. **A delimited word's closer is derived only through the authoritative
   accessors** `tcl_lexer::word_closer_offset` / `word_end_position`, never by
   computing `token.end.offset + 1`. A *non-empty* `{abc}` / `[…]` / `"…"`
   token's inclusive end sits on its **last inner character**, but an *empty*
   `{}` / `[]` / `""` token's end already sits on the **closer** — so
   `end + 1` overshoots, and a trailing empty `{}` swallows the enclosing
   body's `}`. The accessors detect emptiness from the lexer's content
   geometry and stay correct for backslash-escaped quoted words too.
   A caller holding the token and its source but no `SourceMap` uses
   `tcl_lexer::word_closer_offset_in` / `word_span_in`, which give the same
   answer without building a line index. Building a `SourceMap` per word
   rescans the whole document each time, which made every word of a large
   file cost O(file size) (#3174).
   A caller holding source and a byte offset rather than a token uses the
   token-free sibling `tcl_lexer::close_quote_offset` for a `"…"` word — one
   scanner, skipping `\`-escapes and whole `[…]` command substitutions, shared
   by the optimiser's rewrite spans and the minifier's static folds. A
   hand-rolled copy that skips escapes but not substitutions closes
   `"a[foo "b"]c"` on the inner quote and truncates the word
   mid-substitution.
   A caller holding source and the word's own `Span` — but no longer the
   `Token` it came from — uses `tcl_lexer::word_closer_offset_at` /
   `word_span_at`, which answer the same question for `{…}`, `[…]`, `"…"`
   **and** the braced variable form `${name}` (the span already encodes
   whichever `BracedVarStyle` the lexer applied, so it stays release-blind).
   A textual `!text.ends_with('}')` guess is not a substitute: a condition
   ending in a *nested* empty pair — `while {$x eq {}}` — reads as
   already-widened and the outer `}` drops out of the rewrite target.
5. Command and word *ranges* owned by the segmenter use the inner-end
   convention and widen only where they need the closer
   (`SourceMap::range_positions`, the segmenter's `command_span`). Callers
   that need to **slice source** — a refactor edit extracting a word's raw
   text — use the source-aware accessors instead.
   `command_span` widens its final word over a `}` / `]` but deliberately
   **not** over a `"`: `cmd.range` consumers (W105 unbraced-body detection,
   segmenter tiling) rely on the inner-end for quoted words. A caller that
   wants the *whole written command* — the WASM backend interning an
   eval-fallback's text — must restore that closer itself, and decides
   whether one is missing with `tcl_lexer::script_is_complete`
   (`Tcl_CommandComplete`) rather than by re-deriving where the final word
   began: a truncated command is exactly a script that needs more input.
   Slicing the span raw interns `"puts hi` for `"puts hi"`, and the module
   then raises `missing "` instead of `invalid command name "puts hi"`.
6. Backslash decoding has exactly one implementation:
   `tcl_lexer::backslash_subst`, re-exported as `tcl_syntax::backslash::decode`
   ([shared-utility-contracts-rust.md](shared-utility-contracts-rust.md)).

## File-path anchors

- `rust/tcl-lexer/src/lexer.rs` — the tokeniser.
- `rust/tcl-lexer/src/tokens.rs`, `span.rs` — `Token`, `TokenType`, `Span`.
- `rust/tcl-lexer/src/source_map.rs`, `line_index.rs` — offset ↔ position.
- `rust/tcl-lexer/src/ranges.rs` — the authoritative closer accessors.
- `rust/tcl-lexer/src/substitution.rs`, `expr_lexer.rs`,
  `structural_index.rs` — substitution scanning, the `expr` sub-grammar, and
  the structural index.

## Failure modes

- Escape or newline handling collapsing token boundaries.
- Nested substitutions emitting tokens with incorrect offsets.
- Token-kind drift breaking segmenter assumptions.
- A consumer re-deriving a closer arithmetically and overshooting the empty
  case.

## Discoverability

- [Design doc index](../README.md)
- [parsing contracts](parsing.md)
- [the canonical concrete syntax tree](../compiler/syntax-tree.md)
