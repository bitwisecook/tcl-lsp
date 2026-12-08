# #2172 — group 11 receipts (standalone runtime)

Owner: group 11 agent (session_017u5g3JVd1qKpkKB6WB3owE). The TclVM subcases are for groups 2/12. These
notes cover the standalone runtime (`runtime/rust`).

## C rule (pinned 8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0)

`frames.tcl` (`out/`) and `endpoints.tcl` (`endpoints.c.txt`) pin the text that a deferred parse error's
`while executing`/`while compiling` frame quotes.

- 8.6, 9.0, 9.1: `source[commandStart ..= term]`. `term` is the innermost failing position:
  - the opening `"`, `{` or `[` of an unterminated word, even nested (`set y [list [list "a]]` →
    `set y [list [list "`);
  - the `{` of `${` and the `(` of an unterminated array index;
  - the first extra character after a close quote or brace (`set y "a"b`).
- 8.4, 8.5: `commandSize` bytes from the command start (`Tcl_ParseCommand` error path: the parse end, i.e. the
  end of the script). One byte less when `term` is the last byte (`TclEvalEx`/`TclCompileScript`). So
  `set y "a"b; puts hi` quotes the whole remainder, and `set y [` quotes `set y `.
- 8.4 labels a compiled body `while compiling` and adds `(compiling body of proc "p", line 1)`. The standalone
  runtime already matches the labels.

## Standalone base (79857da2)

`endpoints.sa-base.txt` (8.4, 8.6, 9.0 shown) and `out/sa-base-*`: the runtime always quotes the parsed command
range (`log_command_info`, `src[cmd.start..cmd.end]`). That differs on 8.6+ for every unterminated/nested
case. On 8.4/8.5 it differs for multi-command remainders and for a last-byte term. The extra-character rows
match 8.6+ only because the runtime's command ends at the extra character.

## Fix shape (to do)

`WordPart::ParseError` (`runtime/rust/src/parse.rs`) carries the message only. It needs the absolute `term`
offset, set where each error is produced (including nested scripts and `subst.rs`'s `${`). `eval_words`'
first-parse-error raise then logs `..=term` (8.6+) or `..script end` (8.4/8.5, minus a last-byte term) through
the existing `log_command_bytes`.
