# How do APL presentation fields become Tcl variables in the iApp implementation?

- **Status:** answered on 21.1
- **Asked by:** `experiments/name-handling/apl-source-variable-geometry/f5-questions.md`
- **Waiting on it:** the dotted-name/double-underscore convention in the APL model
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

See the source item named in **Asked by**; its text is the full question.

## What is needed

The observations the source item lists, in TMM unless it names another context.

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iApp | Rows Simple and Nested table: see the helper-library question. | [iapp-apl-variable-shapes](../../tcl/bigip-bq-iapp-apl-variable-shapes.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iApp implementation | Simple: `$::basic__addr`, `$:::basic__addr`, `${::basic__addr}` and plain `$basic__addr` (the implementation runs in `::` at level 0) read ROOT; `${:basic__addr}` is `no such variable`; `::basic::addr` and `basic.addr` do not exist; an absent field is `no such variable`. | [apl-simple-operand-forms](../../tcl/bigip-bq-apl-simple-operand-forms.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iApp implementation | Nested table: one global scalar `::ssl__members`, a list of rows, each a braced `column value` block; no array and no `::ssl__members__port`; `iapp::get_items ::ssl__members` refuses the argument. | [apl-nested-table-forms](../../tcl/bigip-bq-apl-nested-table-forms.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | APL parser + iApp | Existing underscores: `s.member_addr`, `s.member__addr` and `s__member.addr` are all accepted; the last two share the global `s__member__addr` (one value; supplying it twice fails at create with `already exists`). Fields with `.`, `:`, `::`, `-`, `è` or a leading digit are refused by the APL parser (`Invalid character`); a leading `__` is accepted (`p____a`). A repeated field or section is refused (`Redefined symbol`). | [apl-existing-underscores-single-value](../../tcl/bigip-bq-apl-existing-underscores-single-value.md) · [apl-existing-underscores](../../tcl/bigip-bq-apl-existing-underscores.md) · [apl-punctuation-dot](../../tcl/bigip-bq-apl-punctuation-dot.md) · [apl-punctuation-double-underscore-start](../../tcl/bigip-bq-apl-punctuation-double-underscore-start.md) · [apl-repeated-field](../../tcl/bigip-bq-apl-repeated-field.md) · [apl-repeated-section](../../tcl/bigip-bq-apl-repeated-section.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iApp implementation | Namespace context: a proc needs `::` or `global` (plain read fails); inside `namespace eval` a plain read falls back to the global (8.4 rules) while `variable` makes a new empty namespace variable; `upvar #0` links; no trace and no array. | [apl-namespace-context](../../tcl/bigip-bq-apl-namespace-context.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iApp implementation | Source roles: a comment, `list {$::basic__addr}` and `list \$::basic__addr` are literal data; `list "$::basic__addr"`, `expr {$::basic__addr eq "ROOT"}` and a proc body read the field when evaluated. | [apl-source-roles](../../tcl/bigip-bq-apl-source-roles.md) |

All evidence files for this question:

- [apl-existing-underscores](../../tcl/bigip-bq-apl-existing-underscores.md)
- [apl-existing-underscores-single-value](../../tcl/bigip-bq-apl-existing-underscores-single-value.md)
- [apl-namespace-context](../../tcl/bigip-bq-apl-namespace-context.md)
- [apl-nested-table-forms](../../tcl/bigip-bq-apl-nested-table-forms.md)
- [apl-punctuation-colon-run](../../tcl/bigip-bq-apl-punctuation-colon-run.md)
- [apl-punctuation-digit-first](../../tcl/bigip-bq-apl-punctuation-digit-first.md)
- [apl-punctuation-dot](../../tcl/bigip-bq-apl-punctuation-dot.md)
- [apl-punctuation-double-underscore-start](../../tcl/bigip-bq-apl-punctuation-double-underscore-start.md)
- [apl-punctuation-hyphen](../../tcl/bigip-bq-apl-punctuation-hyphen.md)
- [apl-punctuation-lone-colon](../../tcl/bigip-bq-apl-punctuation-lone-colon.md)
- [apl-punctuation-non-ascii](../../tcl/bigip-bq-apl-punctuation-non-ascii.md)
- [apl-repeated-field](../../tcl/bigip-bq-apl-repeated-field.md)
- [apl-repeated-section](../../tcl/bigip-bq-apl-repeated-section.md)
- [apl-simple-operand-forms](../../tcl/bigip-bq-apl-simple-operand-forms.md)
- [apl-source-roles](../../tcl/bigip-bq-apl-source-roles.md)
- [iapp-apl-variable-shapes](../../tcl/bigip-bq-iapp-apl-variable-shapes.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `experiments/name-handling/apl-source-variable-geometry/f5-questions.md`:

```markdown
# BIG-IP APL publication questions

Moved on 2026-11-28 to [`evidence/bigip/questions/apl-variable-geometry.md`](../../../evidence/bigip/questions/apl-variable-geometry.md), which keeps this file's original text, the answers and their evidence. BIG-IP questions are asked and answered only under `evidence/bigip/` ([how](../../../evidence/bigip/README.md)).
```


## What the answers mean

Fields are plain globals named `section__field`. The naming convention is not injective: different section and field splits can name the same variable, and the APL parser does not reject that. The parser's identifier grammar is letters, digits and `_`, starting with a letter or `_`.

## Still open

APL presentation callbacks themselves (see apl-callback-boundaries).
