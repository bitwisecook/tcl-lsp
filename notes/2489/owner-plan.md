# #2489 owner plan: duplicate multi-line substitutions report the first copy's line

Worktree `/home/user/wt-2489` @ 8fb9a54cea. Read-only investigation; nothing built.

## 1. C oracle (tclsh 8.4 / 8.5 / 8.6 / 9.0 / 9.1, LANG=C.UTF-8): identical on all five

Script files under `/tmp/claude-0/s/701974631678/scratchpad/cases/` (uncaught, stderr, path -> PATH, exit 1 everywhere):

| case | script body | C trace (all 5 releases) |
|---|---|---|
| `dupword` (the issue script) | `proc s {} {\n  list [set z 1\np] [set z 1\np]\n}` | `... "p" / (procedure "s" line 4) / ... "s" / (file "PATH" line 8)` |
| differing subs (`[set z 1\np] [set y 2\np]`) | control | `(procedure "s" line 4)` |
| `dupscript` (value position -> EVAL_STK) | `  set y [list [set z 1\np] [set z 1\np]]` | `(procedure "s" line 4)` |
| `dupcommand` (single-command stamp) | `  set y [list [p {\n}] [p {\n}]]` (p takes args) | `invoked from within "p {\n}" / (procedure "s" line 3)` |
| `duptop` (top level, no proc) | `list [set z 1\np] [set z 1\np]` at file line 3 | `"p" / invoked from within "list [set z 1\np] [set z 1\np]" / (file "PATH" line 3)` |

Top level: tclsh evaluates the file directly, so no inner line is reported at all, only the statement's line 3.
tclvm before (tracker `repro-vm-before.txt`): `dupword` gives `line 3` on all five.

## 2. How lines are found today: three text searches, not one

The issue names two. There is a third, and the issue's own script goes through it.

1. **`EVAL_STK`**, `rust/tcl-vm/src/exec.rs:5599-5629`. Lines 5605-5615 compute
   `line_base = source_line + newlines(source_cmd_text[..find("[{script}]")]) - 1`
   and store it in `pending.script_line_base`. `Tick::PushScript` moves it into
   `frame.script_line_base` (exec.rs:1658). When the error unwinds,
   `apply_activation_error_context` adds it to errorLine (exec.rs:2232-2233).
   `EVAL_STK` is only emitted at `cmd_subst.rs:1742-1750` (multi-command substitution in
   `emit_inline_cmd_subst_with_tokens_unstamped`) and at `control_flow.rs:611` (fatal tail,
   where the find never matches, so the base is 0).
2. **Runtime word substitution of a pushed literal**: `exec.rs:3437-3439` passes
   `(source_cmd_text, source_line)` to `subst::subst_word`. `rust/tcl-vm/src/subst.rs:522-530`
   computes `line_at(offset) = line + newlines(text[..text.find(word)]) + newlines(word[..offset])`.
   `eval_subst` (subst.rs:107-123) then sets errorLine to `first_line + errorLine - 1`, but only
   for `CommandEvaluation::Compiled`.
   **The issue script (`list [A] [A]` as a statement) takes this path, not `EVAL_STK`.** Trace:
   `emit_call` (statements.rs:1062) -> `list` has no `CodegenHookId`, and
   `try_inline_statement_codegen` has no `List` arm -> generic word loop
   statements.rs:1150-1155 -> `emit_word_from_source` -> `emit_value_interpolated_from_word`.
   There `emit_inline_cmd_subst_from_word` declines because of the separator
   (statements.rs:913-918), and the word falls to `push_word_value(value)` (statements.rs:818),
   which emits a substituting `PUSH`. The `dupscript` variant (value position) is the one that
   reaches `EVAL_STK`.
3. **`stamp_substitution_error_info`**, `rust/tcl-compiler/src/codegen/mod.rs:921-976`. It strips
   `[ ]`, trims leading separators, and sets
   `before = newlines(statement[..statement.find(spelling)]) + leading newlines of the inner text`.
   The line is `tokens.argv[0]`'s line if `tokens` is `Some`, otherwise `span_line() + before`.
   It then writes `ErrorInfoCommand{text, line, nested: true}` on every instruction from `start`
   whose `source_cmd_text` is the statement.
   The `find` only matters when `tokens` is `None`, i.e. every text-only
   `emit_inline_cmd_subst(text)` caller. `dupcommand` is that case: the inner `[p {\n}]` comes
   from the `List` arm -> `emit_cmd_subst_arg` -> `emit_inline_cmd_subst` with no tokens, and
   the second copy gets line 2 where C has 3.
   Callers: statements.rs:366 (AssignExpr), statements.rs:894 (whole-word, normally has tokens),
   cmd_subst.rs:1689.

## 3. Where the position already exists, and the minimal plumbing

### Existing span facts (no new analysis)
- `ir::WordExpr::CommandSubstitution { source: SourceSite }` (ir.rs:174-179) and
  `WordPart::CommandSubstitution` (ir.rs:304-309). `SourceSite.span` starts on the `[`, and
  `provenance` is `Provenance::Source` when built by `word_expr::build` (word_expr.rs:233-237).
- `CommandTokens::word_exprs` / `words()` (ir.rs:483, 637). For a substitution's own command,
  `word_subst::nested_command_words` (word_subst.rs:527-566) re-segments it at the document
  offset, so the nested `word_exprs` carry **absolute** spans. That is what
  `nested_command_tokens(value_word)` hands to `emit_inline_cmd_subst_with_tokens` from the
  assign path (statements.rs:448-449) and the return path (terminator.rs:343-350).
- `CodegenCtx::source_line(span)` (mod.rs:1017) uses the same line frame as `span_line()`,
  which is `instr.source_line`. The `EVAL_STK` base and the stamp already mix the two, so
  results stay consistent.

### Who has a span and who does not
No struct carrying a span reaches the emitters. `CodegenCtx` holds only the statement span
(`current_span`) and per-argument brace flags (`cmd_arg_braced`). The issue's "35" is
`emit_inline_cmd_subst` (10 production + 21 unit tests) plus `emit_inline_cmd_subst_with_tokens`
(4: terminator.rs:350, statements.rs:449, 940, cmd_subst.rs:1670).
`emit_cmd_subst_arg` alone has 47 callers, so threading a parameter through every emitter is not
mechanical. The plan keeps the text-only signatures as `site = None` wrappers and adds the site
only where the IR has it:

| path | span source | change |
|---|---|---|
| statement word -> substituting PUSH (issue script) | `word` in `emit_value_interpolated_from_word` | stamp `substitution_line` on the PUSH |
| assign `set y [..]` (statements.rs:449) | `value_word` | pass `command_substitution_site()` |
| return `[..]` (terminator.rs:350) | `value_word` | same |
| `List` arm args inside a substitution (`dupscript`, `dupcommand`) | aligned nested `tokens.word_exprs[i+1]` | `emit_cmd_subst_arg_at(.., site)` |
| text-only callers (values.rs:453, statements.rs:748/797, expressions.rs:229, cmd_subst.rs:821/879/882/1031/1315/1348, all tests) | none | unchanged; compile-time fallback (below) |

### Signatures to change or add
- `tcl_bytecode::Instruction`: new field `pub substitution_line: u32` (lib.rs:1252ff), default `0`
  in `Instruction::new` (lib.rs:1415ff). It is the only constructor
  (`grep 'release_compiled: None'`). The cache is keyed by build identity, so `cache::VERSION`
  does not need a bump; past field additions did not bump it.
- `ir::WordExpr::command_substitution_site(&self) -> Option<Span>` (new).
- `ir::CommandTokens::substitution_site(&self, index: usize) -> Option<Span>` (new).
- `CodegenCtx::stamp_substitution_error_info(start, spelling, tokens)` -> `+ site: Option<Span>`.
  3 callers: statements.rs:366 (`None`), statements.rs:894 (`None`; tokens win there),
  cmd_subst.rs:1689 (`site`).
- `CodegenCtx::emit_inline_cmd_subst_with_tokens(text, tokens)` -> `+ site: Option<Span>`.
  4 callers: cmd_subst.rs:1670 (`None`), statements.rs:449 (value_word site),
  statements.rs:940 (`None`), terminator.rs:350 (value_word site).
- `emit_inline_cmd_subst_with_tokens_unstamped(text, tokens)` -> `+ site` (1 caller).
- New `emit_inline_cmd_subst_at(text, site)` and `emit_cmd_subst_arg_at(arg, braced, site)`.
  `emit_cmd_subst_arg` becomes `emit_cmd_subst_arg_at(arg, braced, None)`, so its 47 callers
  are untouched.
- New `CodegenCtx::statement_line_of(spelling) -> Option<u32>`: the legacy `find` estimate,
  moved to one place at compile time and used only when there is no site.
- `tcl_vm::subst::subst_word(word, vm, evaluation, statement: Option<(&str,u32)>)` ->
  `word_line: Option<u32>`. 1 caller (exec.rs:3439).

With this, the VM does no text search. The fallback runs once at compile time, and only for
emitters with no source site. It gives exactly today's result for them, so they do not regress.
Dropping it (falling back to `span_line()`) is possible, but it would regress the 10 text-only
paths on multi-line statements. Not recommended in this issue.

## 4. Proposed diff (not applied)

```diff
--- a/rust/tcl-bytecode/src/lib.rs
+++ b/rust/tcl-bytecode/src/lib.rs
@@ pub struct Instruction {
     /// Original command text for `errorInfo`.
     pub source_cmd_text: String,
+    /// The line, in [`Self::source_line`]'s frame, that the command
+    /// substitution this instruction evaluates starts on: the line of an
+    /// `EVAL_STK`'s `[`, or the line a substituting `PUSH1`/`PUSH4`'s word
+    /// starts on. `0` when unknown.
+    pub substitution_line: u32,
@@ impl Instruction { pub fn new
             source_cmd_text: String::new(),
+            substitution_line: 0,
```

```diff
--- a/rust/tcl-vm/src/exec.rs
+++ b/rust/tcl-vm/src/exec.rs
@@ Op::PUSH1 / PUSH4 substituting branch (~3437)
-                    let statement = Some((instr.source_cmd_text.as_str(), instr.source_line))
-                        .filter(|(text, line)| !text.is_empty() && *line != 0);
-                    match crate::subst::subst_word(raw, self, instr.evaluation, statement) {
+                    let word_line = Some(instr.substitution_line).filter(|line| *line != 0);
+                    match crate::subst::subst_word(raw, self, instr.evaluation, word_line) {
@@ Op::EVAL_STK (~5605)
                 let script = pop(f).to_str().to_string();
-                // A command substitution's script: where in the statement it
-                // starts, which `errorLine` counts from.
-                let line_base =
-                    instr
-                        .source_cmd_text
-                        .find(&format!("[{script}]"))
-                        .map_or(0, |at| {
-                            let before = instr.source_cmd_text[..at].matches('\n').count();
-                            (instr.source_line + u32::try_from(before).unwrap_or(0))
-                                .saturating_sub(1)
-                        });
+                // A command substitution's script: `errorLine` counts from
+                // the line before the one its `[` is on.
+                let line_base = instr.substitution_line.saturating_sub(1);
```

```diff
--- a/rust/tcl-vm/src/subst.rs
+++ b/rust/tcl-vm/src/subst.rs
@@ pub fn subst_word(
-    statement: Option<(&str, u32)>,
+    word_line: Option<u32>,
 ) -> Result<Value, TclError> {
     let b = word.as_bytes();
     let n = b.len();
-    // The line a substitution at `offset` in the word starts on, within the
-    // statement (its text and first line) holding the word.
-    let line_at = |offset: usize| {
-        statement.map(|(text, line)| {
-            let before = text
-                .find(word)
-                .map_or(0, |at| text[..at].matches('\n').count())
-                + word[..offset].matches('\n').count();
-            line + u32::try_from(before).unwrap_or(0)
-        })
-    };
+    // The line a substitution at `offset` in the word starts on.
+    let line_at = |offset: usize| {
+        word_line
+            .map(|line| line + u32::try_from(word[..offset].matches('\n').count()).unwrap_or(0))
+    };
```
(Update the doc comment of `subst_word` and any tests in subst.rs that pass `statement`.
Grep showed none outside exec.rs.)

```diff
--- a/rust/tcl-compiler/src/ir.rs
+++ b/rust/tcl-compiler/src/ir.rs
@@ impl WordExpr {
+    /// Where this word, a whole command substitution written in the source,
+    /// starts (its `[`).
+    #[must_use]
+    pub fn command_substitution_site(&self) -> Option<Span> {
+        match self {
+            Self::CommandSubstitution { source, .. } if source.provenance == Provenance::Source => {
+                Some(source.span)
+            }
+            _ => None,
+        }
+    }
@@ impl CommandTokens {
+    /// [`WordExpr::command_substitution_site`] of word `index`.
+    #[must_use]
+    pub fn substitution_site(&self, index: usize) -> Option<Span> {
+        self.word_exprs.get(index)?.command_substitution_site()
+    }
```

```diff
--- a/rust/tcl-compiler/src/codegen/mod.rs
+++ b/rust/tcl-compiler/src/codegen/mod.rs
+    /// The line the first copy of `spelling` in the statement being emitted
+    /// starts on: the estimate for an emitter that has no source site for
+    /// its substitution. `None` when the statement does not hold it.
+    pub(crate) fn statement_line_of(&self, spelling: &str) -> Option<u32> {
+        let statement = self.command_span_text();
+        let at = statement.find(spelling)?;
+        let before = u32::try_from(statement[..at].matches('\n').count()).unwrap_or(0);
+        Some(self.span_line() + before)
+    }
+
@@ pub(crate) fn stamp_substitution_error_info(
         spelling: &str,
         tokens: Option<&crate::ir::CommandTokens>,
+        site: Option<Span>,
     ) {
@@
         let statement = self.command_span_text();
-        let before = statement
-            .find(spelling)
-            .map_or(0, |at| statement[..at].matches('\n').count())
-            + inner[..inner.len() - text.len()].matches('\n').count();
+        let leading =
+            u32::try_from(inner[..inner.len() - text.len()].matches('\n').count()).unwrap_or(0);
+        let start = site.map_or_else(
+            || self.statement_line_of(spelling).unwrap_or_else(|| self.span_line()),
+            |site| self.source_line(site),
+        );
         let line = tokens
             .and_then(|tokens| tokens.argv.first())
             .map(|word| self.source_line(*word))
             .filter(|&line| line != 0)
-            .unwrap_or_else(|| self.span_line() + u32::try_from(before).unwrap_or(0));
+            .unwrap_or(start + leading);
```
(`statement` is still needed for the instruction filter below it.)

```diff
--- a/rust/tcl-compiler/src/codegen/values.rs
+++ b/rust/tcl-compiler/src/codegen/values.rs
@@ pub fn push_lit(&mut self, value: &str) {
         let idx = self.literals.intern(value);
         let op = if idx < 256 { Op::PUSH1 } else { Op::PUSH4 };
-        self.emit_comment(
+        let push = self.emit_comment(
             op,
             vec![Operand::Imm(bytecode_imm(idx))],
             &format!("\"{}\"", esc(value, 40)),
         );
+        // Where a word substituted at run time starts, until a caller that
+        // holds its source site says exactly.
+        if value.contains('[') && !self.command_span_text().is_empty() {
+            self.instructions[push].substitution_line =
+                self.statement_line_of(value).unwrap_or_else(|| self.span_line());
+        }
     }
```
(`command_span_text` is private to mod.rs. Make it `pub(crate)`, or move this fallback into a
`pub(crate) fn stamp_word_line(&mut self, at, value)` helper in mod.rs. This fallback
reproduces `subst_word`'s old not-found behaviour (`line + 0`) and its "empty text -> None".)

```diff
--- a/rust/tcl-compiler/src/codegen/statements.rs
+++ b/rust/tcl-compiler/src/codegen/statements.rs
@@ fn emit_assign_value (~449)
-            self.emit_inline_cmd_subst_with_tokens(value, nested.as_ref());
+            self.emit_inline_cmd_subst_with_tokens(
+                value,
+                nested.as_ref(),
+                value_word.and_then(WordExpr::command_substitution_site),
+            );
@@ fn emit_value_interpolated_from_word, final arm (~818)
-        self.push_word_value(value);
+        let push = self.instructions.len();
+        self.push_word_value(value);
+        // The word's own line, so the run-time substitution names the copy
+        // it is rather than the first like it in the statement.
+        if let Some(span) = word
+            .map(WordExpr::source)
+            .filter(|source| source.provenance == crate::ir::Provenance::Source)
+            .map(|source| source.span)
+            && let Some(instruction) = self.instructions.get_mut(push)
+            && instruction.substitution_line != 0
+        {
+            instruction.substitution_line = self.source_line(span);
+        }
```
(The `!= 0` guard restricts the stamp to a substituting push. Borrow order: compute
`self.source_line(span)` before `get_mut`.)
```diff
@@ fn try_emit_whole_cmd_subst_with_tokens (~894)
-            self.stamp_substitution_error_info(start, value.trim(), tokens);
+            self.stamp_substitution_error_info(start, value.trim(), tokens, None);
@@ source-aware introspection (~940)
-            self.emit_inline_cmd_subst_with_tokens(value, tokens);
+            self.emit_inline_cmd_subst_with_tokens(value, tokens, None);
@@ Statement::AssignExpr (~366)
-                self.stamp_substitution_error_info(expr_start, fallback_value.trim(), None);
+                self.stamp_substitution_error_info(expr_start, fallback_value.trim(), None, None);
```

```diff
--- a/rust/tcl-compiler/src/codegen/emitter/terminator.rs
+++ b/rust/tcl-compiler/src/codegen/emitter/terminator.rs
@@ (~350)
-            self.emit_inline_cmd_subst_with_tokens(val, tokens.as_ref());
+            let site = value_word
+                .as_ref()
+                .and_then(crate::ir::WordExpr::command_substitution_site);
+            self.emit_inline_cmd_subst_with_tokens(val, tokens.as_ref(), site);
```

```diff
--- a/rust/tcl-compiler/src/codegen/cmd_subst.rs
+++ b/rust/tcl-compiler/src/codegen/cmd_subst.rs
@@ pub fn emit_cmd_subst_arg(&mut self, arg: &str, braced: bool) {
+    pub fn emit_cmd_subst_arg(&mut self, arg: &str, braced: bool) {
+        self.emit_cmd_subst_arg_at(arg, braced, None);
+    }
+
+    /// [`Self::emit_cmd_subst_arg`] for a word whose source `site` is known,
+    /// so a substitution it is names its own line.
+    pub(crate) fn emit_cmd_subst_arg_at(&mut self, arg: &str, braced: bool, site: Option<Span>) {
         ... (body unchanged except the `[`…`]` branch)
-                self.emit_inline_cmd_subst(arg);
+                self.emit_inline_cmd_subst_at(arg, site);
                 self.place_label(&sc_end);
             } else {
-                self.emit_inline_cmd_subst(arg);
+                self.emit_inline_cmd_subst_at(arg, site);
             }
@@ pub fn emit_inline_cmd_subst(&mut self, text: &str) {
-        self.emit_inline_cmd_subst_with_tokens(text, None);
+        self.emit_inline_cmd_subst_with_tokens(text, None, None);
     }
+
+    /// [`Self::emit_inline_cmd_subst`] of a substitution written at `site`.
+    pub(crate) fn emit_inline_cmd_subst_at(&mut self, text: &str, site: Option<Span>) {
+        self.emit_inline_cmd_subst_with_tokens(text, None, site);
+    }
@@ pub fn emit_inline_cmd_subst_with_tokens(
         text: &str,
         tokens: Option<&CommandTokens>,
+        site: Option<Span>,
     ) {
         let start = self.instructions.len();
-        self.emit_inline_cmd_subst_with_tokens_unstamped(text, tokens);
+        self.emit_inline_cmd_subst_with_tokens_unstamped(text, tokens, site);
         if has_command_separator(text) {
             self.stamp_substitution_script(start);
         } else {
-            self.stamp_substitution_error_info(start, text, tokens);
+            self.stamp_substitution_error_info(start, text, tokens, site);
         }
@@ fn emit_inline_cmd_subst_with_tokens_unstamped(
         text: &str,
         tokens: Option<&CommandTokens>,
+        site: Option<Span>,
     ) {
         if has_command_separator(text) {
             ...
             self.push_lit(&format!("{{{inner}}}"));
-            self.emit(Op::EVAL_STK, vec![]);
+            let eval = self.emit(Op::EVAL_STK, vec![]);
+            self.instructions[eval].substitution_line = site.map_or_else(
+                || self.statement_line_of(text).unwrap_or(0),
+                |site| self.source_line(site),
+            );
             return;
         }
         let Some((mut parts, expanded)) = self.cmd_subst_parts(text) else {
             return;
         };
         let tokens = if expanded { None } else { tokens };
+        // Each word's source site, where the snapshot still spells the
+        // words this parse found (read before introspection renames any).
+        let sites: Vec<Option<Span>> = tokens
+            .filter(|tokens| {
+                tokens.words_align_with_argv_text()
+                    && tokens.argv_texts.len() == parts.len()
+                    && tokens.argv_texts.iter().zip(&parts).all(|(word, (text, _))| word == text)
+            })
+            .map(|tokens| (0..parts.len()).map(|index| tokens.substitution_site(index)).collect())
+            .unwrap_or_default();
@@ List arm
             Some((InlineCodegenHookId::List, _)) if !args.is_empty() && !text.contains("{*}") => {
                 self.used_inline_cmd_subst = true;
-                for (a, b) in args {
-                    self.emit_cmd_subst_arg(a, *b);
+                for (index, (a, b)) in args.iter().enumerate() {
+                    let site = sites.get(index + 1).copied().flatten();
+                    self.emit_cmd_subst_arg_at(a, *b, site);
                 }
```
Notes:
- `use tcl_lexer::Span;` is needed in cmd_subst.rs. The alignment predicate duplicates
  statements.rs:907-913, so factor it into `CommandTokens::spells(&self, words: &[(String,bool)]) -> bool`
  (better a `&[&str]` signature if `ir` should not see codegen tuples) and use it in both places.
- `fallback EVAL_STK = statement_line_of(text).unwrap_or(0)` matches the old VM exactly: the old
  `find("[{script}]")` with `text` = `[inner]` and base 0 when not found. The VM subtracts 1.
- Same-pattern follow-ups, not needed for "done": the generic `_` arm
  (`emit_generic_cmd_subst` -> `emit_cmd_word`) and Template words (zip
  `WordPart::CommandSubstitution` sites with `SubstPart::Cmd` at statements.rs:748/797).
- No analysis code is touched (ssa/analyser/cfg_builder). Only IR helpers, codegen, the bytecode
  field and the VM read.

## 5. Regression test (`rust/tcl-vm-cli/tests/script_errors.rs`)

Append to `NESTED_CASES` after `"lines.tcl"`. `a_nested_error_logs_each_level_the_release_evaluates`
runs it, and the expectations are the C output above, identical on all five releases.

```rust
    (
        "dupword.tcl",
        "proc p {} {global n; if {[incr n] == 2} {error boom}}\nset n 0\n\
         proc s {} {\n  list [set z 1\np] [set z 1\np]\n}\ns\n",
        &[(
            &["8.4", "8.5", "8.6", "9.0", "9.1"],
            "boom\n    while executing\n\"error boom\"\n    \
                 (procedure \"p\" line 1)\n    invoked from within\n\"p\"\n    \
                 (procedure \"s\" line 4)\n    invoked from within\n\"s\"\n    \
                 (file \"PATH\" line 8)\n",
        )],
    ),
    (
        "dupscript.tcl",
        "proc p {} {global n; if {[incr n] == 2} {error boom}}\nset n 0\n\
         proc s {} {\n  set y [list [set z 1\np] [set z 1\np]]\n}\ns\n",
        &[(
            &["8.4", "8.5", "8.6", "9.0", "9.1"],
            "boom\n    while executing\n\"error boom\"\n    \
                 (procedure \"p\" line 1)\n    invoked from within\n\"p\"\n    \
                 (procedure \"s\" line 4)\n    invoked from within\n\"s\"\n    \
                 (file \"PATH\" line 8)\n",
        )],
    ),
    (
        "dupcommand.tcl",
        "proc p {args} {global n; if {[incr n] == 2} {error boom}}\nset n 0\n\
         proc s {} {\n  set y [list [p {\n}] [p {\n}]]\n}\ns\n",
        &[(
            &["8.4", "8.5", "8.6", "9.0", "9.1"],
            "boom\n    while executing\n\"error boom\"\n    \
                 (procedure \"p\" line 1)\n    invoked from within\n\"p {\n}\"\n    \
                 (procedure \"s\" line 3)\n    invoked from within\n\"s\"\n    \
                 (file \"PATH\" line 8)\n",
        )],
    ),
    (
        "duptop.tcl",
        "proc p {} {global n; if {[incr n] == 2} {error boom}}\nset n 0\n\
         list [set z 1\np] [set z 1\np]\n",
        &[(
            &["8.4", "8.5", "8.6", "9.0", "9.1"],
            "boom\n    while executing\n\"error boom\"\n    \
                 (procedure \"p\" line 1)\n    invoked from within\n\"p\"\n    \
                 invoked from within\n\"list [set z 1\np] [set z 1\np]\"\n    \
                 (file \"PATH\" line 3)\n",
        )],
    ),
```
Caution: the `\` + newline continuation in a Rust string literal swallows the next line's leading
whitespace. The sources above put no needed spaces after a continuation (`\n\` then `proc`), so
they are exact. `dupword` is the issue's reported case (PUSH/subst_word path). `dupscript` covers
the `EVAL_STK` path. `dupcommand` covers the stamp's duplicate case. `duptop` pins the
directly-evaluated top level, which should already pass. If it fails before the change, that is a
separate bug: drop the case and file it rather than fix it here.

Also add a codegen unit test in cmd_subst.rs `mod tests`. Compile `dupcommand`'s `s` body and
assert that the two `ErrorInfoCommand.line`s stamped for `p {\n}` differ (2 then 3, in the body's
frame). Then assert the two `EVAL_STK`s from `dupscript` carry `substitution_line` 2 and 3.

## Verify (owner, after the build is allowed)
`cargo test -p tcl-vm-cli --test script_errors`, `cargo test -p tcl-compiler cmd_subst`,
`cargo test -p tcl-vm subst`, the tracker repro diff on all five releases, and
`cargo clippy --all-targets -- -D warnings` (pedantic, no new `#[allow]`). Use
`tcl explore` / the compiler-explorer skill to confirm that the `dupscript` nested
`argv_texts` equal the `parse_cmd_parts` spellings. If they do not, the sites fall back silently,
and only `dupscript`/`dupcommand` would fail.
