# Does a source literal's numeric reading follow its string after another command read it?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` section 6 item 17
- **Waiting on it:** `expr_operand_literal_reading` in `rust/tcl-compiler/tests/it_5/optimiser_coverage/constant_folding.rs`
- **Releases wanted:** the releases in public support per F5 K5902 (owner decision, 26 November 2026); 17.1.x, 17.5.x and 21.1.x are pinned for live coverage (plan Q1)

## Why it is asked

See the source item named in **Asked by**; its text is the full question.

## What is needed

The observations the source item lists, in TMM unless it names another context.

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM RULE_INIT | `2` for `%f`, `%e`, `lsort -real`, `binary format d`, `double()` and after `call`; `9` for `010`. | [numeric-reading-after-other-command](../../tcl/bigip-bq-numeric-reading-after-other-command.md) |

All evidence files for this question:

- [numeric-reading-after-other-command](../../tcl/bigip-bq-numeric-reading-after-other-command.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` section 6 item 17:

```markdown
17. **A source literal read numerically after another command read it.** Not
    a naming question; the optimiser's (`expr_operand_literal_reading` in
    `rust/tcl-compiler/tests/it_5/optimiser_coverage/constant_folding.rs`).
    On every tclsh from 8.4.20 to 9.1.0 the numeric reading of a variable
    holding a source literal follows its string whatever read the shared
    object first, so the optimiser folds `$a` into an expression there. F5
    units stay declined until TMM answers. In `when HTTP_REQUEST`, log the
    result of each:
    - `set a 1; format %f $a; log local0. [expr {$a + 1}]`
    - `set a 1; format %e $a; log local0. [expr {$a + 1}]`
    - `set a 1; lsort -real [list $a 0]; log local0. [expr {$a + 1}]`
    - `set a 1; binary format d $a; log local0. [expr {$a + 1}]`
    - `set a 1; expr {double($a)}; log local0. [expr {$a + 1}]`
    - `set a 010; format %f $a; log local0. [expr {$a + 1}]`
    - and the same with a `proc g {} {format %f 1}` defined in the rule and
      `call g` before `set a 1`.
    tclsh 8.4.20 prints `2` for each of the first five and `9` for the
    sixth. If TMM prints `2.0` for any, F5 must keep declining; if it
    prints what 8.4 does, F5 units may take the 8.4 fold once it exists.
```


## What the answers mean

TMM prints what 8.4 does; F5 units may take the 8.4 fold. Run in `RULE_INIT`, not `HTTP_REQUEST` as the check names.

## Still open

17.1.x, 17.5.x.
