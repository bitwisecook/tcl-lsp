# KCS: feature — Test Panel

> **Audience:** User
> **Type:** Functionality

## Summary

Run tcltest tests from the editor: one test, one file, or the whole workspace, with the results beside the code.

## Applies to

VS Code, JetBrains

## Availability

| Context | How |
|---------|-----|
| VS Code | Testing view, and the run button beside each test |
| JetBrains | Run button beside each test, and *Run* in the menu of a test file |

## How to use

- **VS Code**: open the Testing view. **Tcl Tests** lists the `.test` files of
  the workspace, and each open Tcl file that has tests. Use the run button of
  a test, a file or the whole tree. A failed test shows the expected and the
  actual result as a comparison.
- **JetBrains**: open a test file and use the button beside a test, or
  right-click the file and select *Run*. The results are in the Run window,
  where *Rerun Failed Tests* runs only those. *Edit Configurations* → *Tcl
  Test* has the shell, the working directory and the options for tcltest.

The editor saves a changed file before it runs it. Each file runs in a process
of its own, in the directory of the file.

## Settings

VS Code has these settings. JetBrains keeps the same values in each run
configuration.

- `tclLsp.testing.include` — files that the Testing view lists. Default
  `**/*.test`.
- `tclLsp.testing.shell` — `tclsh`, `tcltest`, `wish` or `tktest`. Default
  `tclsh`. The shell is found in the active Tcl environment, then on `PATH`.
- `tclLsp.testing.shellPath` — an executable to use in place of that shell.
- `tclLsp.testing.options` — options for tcltest itself, such as
  `-constraints` and `knownBug`.

## Operational context

The language server lists the tests, so an unsaved edit moves the buttons with
it. A run starts the same `tcl-lsp-server` binary with `--tcltest`, which runs
the file in the shell and reports each result as
[JSON](../../references/tcl-test-json.md). `tcl test` gives the same results in
a terminal.

Tcl's own test suite needs commands such as `testobj`, which only the
`tcltest` shell has. That shell comes from `make tcltest` in Tcl's source, and
`tktest` from Tk's. With another shell those tests are skipped. The editor then
says how many tests need the shell, and VS Code offers to run them with it.

## Failure modes

- A test whose name is computed, such as `foo-$i`, has no button. It joins the
  list when its file runs.
- VS Code offers no runs in a workspace that is not trusted, because a test
  file is a program.
- The browser and WebAssembly servers cannot start a Tcl shell, so there is no
  panel.

## Test anchors

- `editors/vscode/src/test/tclTests.test.ts`
- `editors/jetbrains/src/test/kotlin/com/tcllsp/jetbrains/testing/TestProtocolTest.kt`
- `rust/tcl-lsp-server/tests/e2e/document_symbols.rs`

## Example

```tcl
package require tcltest
namespace import ::tcltest::*

test double-1.1 {doubles a number} -body {
    expr {4 * 2}
} -result 9
```

Run the button beside `double-1.1`. The test fails, and the comparison shows
`9` as the expected result and `8` as the actual one.

## Discoverability

- [KCS feature index](README.md)
- [VS Code extension contracts](../../../docs/design/contracts/vscode-extension.md)
