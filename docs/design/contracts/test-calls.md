# Test calls

How the toolchain reads `tcltest::test`, and what a consumer may ask of it.

## One reader

A test can be written in three ways, which run the same scripts:

```tcl
test a-1 {adds} -constraints unix -body {expr {1 + 1}} -result 2
test a-1 {adds} {-constraints unix -body {expr {1 + 1}} -result 2}
test a-1 {adds} unix {expr {1 + 1}} 2
```

The registry describes them as data in `CommandSpec::test_call`
(`tcl_registry::test_call::TestCallSpec`), and `TestCallSpec::layout` is the
only code that reads a call. No consumer names `test`, looks for `-body`, or
counts the words itself. A wrapper package whose test command has the same
forms needs only a `test_call` in its spec.

| Type | What it says |
|---|---|
| `TestCallSpec` | the forms of the command, and the constraints the package defines itself |
| `TestCall` | which argument gives which `TestPart`, the form, and why the command refuses the call |
| `constraint_names` | the names in a constraints value, read as tcltest reads it |

`layout` answers `None` when a word that decides the layout is computed
(`test a b {*}$options`), and then nothing is assumed about the call. Of an
option written twice the last one counts, as in Tcl. An odd number of words
after the description is always the form without options, also with a computed
constraint (`test a b $c {…} 1`), because options come in pairs.

## Options in one word

Consumers of words never see the second form: `tcl_compiler::packed_options`
writes the options as words of their own, at their real place in the source.
`TestCall::form` still says `PackedOptions`, because this form differs in two
ways, which matter to a check:

- tcltest strips the white space around each value. `-result { a }` expects `a`
  there, and ` a ` in the form with options as words. The values in a
  `TestCase` are already stripped.
- The list may end with an option that has no value. It is empty then, and not
  the error (`MissingValue`) it is as separate words.

The analyser unpacks the options before it dispatches the command, and the replay behind
W210 before it orders the scripts. Lowering does not, because the bytecode has
to keep the call as it was written.

## What the analyser records

`AnalysisResult::test_cases` has one `TestCase` for each call, in source order,
also from inside procedures and namespaces:

- `words`: each argument with its span and, unless it is a script, its constant
  value;
- `call`: the `TestCall`, and `part(TestPart::…)`, `name()`, `description()`
  for its words;
- `constraints` and `constraint_form`: each constraint name where it is
  written. In `All` every one has to hold. In `Expression` (`{unix || win}`)
  one missing constraint does not mean that the test is skipped. In `Computed`
  (`{$x > 1}`) no name is known;
- `namespace`: where the scripts of the test run.

A check reads these facts. It does not go back to the text of the call.

## Checks on a call

`analyser/diagnostics/test_calls.rs` reports what tcltest refuses or can never
satisfy: W154 (`TestCall::defect`), W155 (match mode), W156 (return code), W157
(constraint) and E208 for an expected value under `-match regexp` that does not
compile. What the package itself knows comes from `TestCallSpec`:
`match_modes`, `regexp_mode`, `code_names`, `constraints`.

W155 and W157 say that something does not exist, so every definition there can
be has to be known. The analyser records two facts:

- `AnalysisResult::undefined_test_names`: the names that a test uses and its
  own file does not define. The analyser reports them itself only when the file
  loads no other file.
- `AnalysisResult::unlisted_definitions`: the kinds of which a file may define
  more than it shows. It computes a name, loads a library, mentions one of the
  package's variables (`TestCallSpec::state`), calls a command that runs a
  script from outside (`TestCallSpec::loaders`), or calls one of
  `TestCallSpec::definers` by a bare name that it does not import itself.

With a workspace, `settle_cross_file_calls` decides instead, for the command
line and the editor alike. `WorkspaceIndex::program_definitions` joins the
definitions of all files that run together with the test file. There is no
report when one of these files has unlisted definitions of that kind, sources a
file that is not found, or requires a package that neither the registry nor the
workspace knows. A procedure that defines a name counts whether or not it is
called.

W157 is a warning only for a name close to a known one. Tcl's own suites use
names that nothing defines to switch a test off, so any other name is a hint.

## `tclsh FILE` and `tcltest FILE`

These are different programs. `tcltest` is `tclsh` linked with C commands for
Tcl's own tests (`testobj`, `testevent`), which it provides as package
`Tcltest` (8.x) or `tcl::test` (9.x). `wish` and `tktest` differ in the same
way for Tk. The Tcl package `tcltest`, which has `test`, is the same in both.

- A file is analysed the same way for either program. A command that only the
  test shell has is known, and gives W120 with a message that names the shell,
  unless the file looks whether the command exists.
- `tcl test` runs a file with `tclsh` unless `--shell` or `--tclsh` says
  otherwise. When tests were skipped only because the shell has no test
  commands, it says so. [Its JSON output](../../references/tcl-test-json.md) has
  the kind of shell that ran, and marks these tests.
- `tcl_registry::test_shell` states which package belongs to which shell.
