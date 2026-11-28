# Is the interpreter behind tmsh `cli script` the `scriptd` build of f5-tcl, or a third build?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/plan.md` Q11
- **Waiting on it:** item 301 (modelling the `cli script` interpreter); `Family::F5Tcl` dialect rows
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

Item 301 needs to know whether `cli script` can share the iApp/iCall model. Known differences were in `tcl_platform` and `info vartype`.

## What is needed

In a `cli script`, an iApp implementation, iCall and TMM: `tcl_platform` (including `wordSize`), `info patchlevel`, `info vartype`, `info commands`, namespace and level, library and packages.

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | cli, iApp, iCall, TMM, tclsh 8.4/8.5 | `cli script`, iApp and iCall all report 8.4.6, `wordSize 4`, 96 commands and `/usr/share/compat-tcl8.4/`. `cli script` differs: `user root`, runs in `::script` at level 1, loads no package index (`package names` is `Tcl`), and `info vartype` cannot see a global set from it. TMM is 8.4.6 with `wordSize 8`, `os BIG-IP`, `tmmVersion 26`, 152 commands. On-box `tclsh8.4` is 8.4.13, threaded, `wordSize 8`. | [identity-tmm](../../tcl/bigip-bq-identity-tmm.md) · [identity-cli](../../tcl/bigip-bq-identity-cli.md) · [identity-iapp](../../tcl/bigip-bq-identity-iapp.md) · [identity-icall](../../tcl/bigip-bq-identity-icall.md) · [identity-tclsh84](../../tcl/bigip-bq-identity-tclsh84.md) · [identity-tclsh85](../../tcl/bigip-bq-identity-tclsh85.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | cli, iApp, iCall, TMM, tclsh 8.4/8.5 | Parse parity: the 39 cases of `suites/10-context-parity.cases` give identical results in TMM, `cli script`, iApp and iCall (newline before a braced body continues the command, adjacent braced words chain, `{*}` is not expansion, word operators work), except environment: `exec` is absent in TMM, the namespace is `::script` in `cli script`, and `package names` differs. 21 of 40 results differ from tclsh 8.4.13. | [context-parity-tmm](../../tcl/bigip-bq-context-parity-tmm.md) · [context-parity-cli](../../tcl/bigip-bq-context-parity-cli.md) · [context-parity-iapp](../../tcl/bigip-bq-context-parity-iapp.md) · [context-parity-icall](../../tcl/bigip-bq-context-parity-icall.md) · [context-parity-tclsh84](../../tcl/bigip-bq-context-parity-tclsh84.md) · [context-parity-tclsh85](../../tcl/bigip-bq-context-parity-tclsh85.md) |

All evidence files for this question:

- [context-parity-cli](../../tcl/bigip-bq-context-parity-cli.md)
- [context-parity-iapp](../../tcl/bigip-bq-context-parity-iapp.md)
- [context-parity-icall](../../tcl/bigip-bq-context-parity-icall.md)
- [context-parity-tclsh84](../../tcl/bigip-bq-context-parity-tclsh84.md)
- [context-parity-tclsh85](../../tcl/bigip-bq-context-parity-tclsh85.md)
- [context-parity-tmm](../../tcl/bigip-bq-context-parity-tmm.md)
- [identity-cli](../../tcl/bigip-bq-identity-cli.md)
- [identity-iapp](../../tcl/bigip-bq-identity-iapp.md)
- [identity-icall](../../tcl/bigip-bq-identity-icall.md)
- [identity-tclsh84](../../tcl/bigip-bq-identity-tclsh84.md)
- [identity-tclsh85](../../tcl/bigip-bq-identity-tclsh85.md)
- [identity-tmm](../../tcl/bigip-bq-identity-tmm.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/plan.md` Q11:

```markdown
- **Q11. The tmsh `cli script` interpreter.** Is the interpreter that runs tmsh `cli script` objects the `scriptd` build of f5-tcl, or a third build? Item 301 needs the answer to model it. Known differences: it differs from iApps' `scriptd` in `tcl_platform` and `info vartype`.

  **Open.** For an agent with access to the lab BIG-IP on `tank`: in a `cli script`, in an iApp template's implementation and in iRules (where it applies), compare `tcl_platform` (including `wordSize`), `info patchlevel`, `info vartype` behaviour, `info commands` and the parse-parity cases in [the parser measurements](../../design/f5/bigip-irule-parser-measurements.md). Record the evidence under `evidence/bigip/`, and answer: `scriptd`, or a third build named by the evidence.
```


## What the answers mean

`cli script` runs the same 32-bit f5-tcl 8.4.6 build as scriptd (same patch level, word size, library and command set), hosted by `tmsh` rather than scriptd: no package index is loaded and the body runs as a proc in `::script`. Model it as the scriptd build with a different host frame and no packages, not a third build.

## Still open

Nothing for 21.x.
