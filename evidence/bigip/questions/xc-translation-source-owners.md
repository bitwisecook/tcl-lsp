# Which command-head spellings, wrappers, `switch` subjects and `class` operands reach the HTTP getters in TMM?

- **Status:** answered on 21.1
- **Asked by:** `experiments/name-handling/f5/requests/xc-translation-source-owners-20261014.md`
- **Waiting on it:** the XC translator's source owners (`f5-xc`)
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
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM traffic | `[HTTP::path]`, `["HTTP::path"]`, `[{HTTP::path}]`, `[HTTP\x3a\x3apath]` and `[::HTTP::path]` all reach the getter. | [xc-head-plain](../../tcl/bigip-bq-xc-head-plain.md) · [xc-head-quoted](../../tcl/bigip-bq-xc-head-quoted.md) · [xc-head-braced](../../tcl/bigip-bq-xc-head-braced.md) · [xc-head-escaped](../../tcl/bigip-bq-xc-head-escaped.md) · [xc-head-rooted](../../tcl/bigip-bq-xc-head-rooted.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM traffic | `string tolower [HTTP::path]` and `string {tolower} …` → `/probe/path`; `string tolower {[HTTP::path]}` → `[http::path]`; `HTTP::path extra` is the setter (returns empty); `[HTTP::path; HTTP::method]` → `GET`. `switch` on `[HTTP::path]` and `"[HTTP::path]"` selects the path arm, `{[HTTP::path]}` the literal arm. The first runs of these cases were contaminated by the `proc HTTP::path` replacement and were repeated after a TMM restart. | [xc-wrapper-tolower](../../tcl/bigip-bq-xc-wrapper-tolower.md) · [xc-wrapper-extra-arg](../../tcl/bigip-bq-xc-wrapper-extra-arg.md) · [xc-switch-quoted](../../tcl/bigip-bq-xc-switch-quoted.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM | `proc HTTP::path` at the top level is refused (`namespace is not allowed in proc name`); created at run time it replaces the getter everywhere (see shadowing). | [xc-proc-replacement-top-level](../../tcl/bigip-bq-xc-proc-replacement-top-level.md) · [xc-proc-replacement-rule-init](../../tcl/bigip-bq-xc-proc-replacement-rule-init.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM traffic | A proc reads the getters from `HTTP_REQUEST` (`/probe/Path`, `GET`) and errors from `CLIENT_ACCEPTED`; it runs in `::` at level 3; the attach check sees a getter in a proc called from `RULE_INIT` and refuses the virtual server. | [xc-proc-getter-events-only](../../tcl/bigip-bq-xc-proc-getter-events-only.md) · [xc-proc-getter-contexts](../../tcl/bigip-bq-xc-proc-getter-contexts.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM traffic | `class match [HTTP::method]` and `[IP::client_addr]` → 1; the literal `{[HTTP::method]}` → 0. A data group named with `::` or holding a `[HTTP::method]` key is refused by the tmsh parser. | [xc-class-operands-plain](../../tcl/bigip-bq-xc-class-operands-plain.md) · [xc-class-operands](../../tcl/bigip-bq-xc-class-operands.md) |

All evidence files for this question:

- [xc-class-operands](../../tcl/bigip-bq-xc-class-operands.md)
- [xc-class-operands-plain](../../tcl/bigip-bq-xc-class-operands-plain.md)
- [xc-head-braced](../../tcl/bigip-bq-xc-head-braced.md)
- [xc-head-escaped](../../tcl/bigip-bq-xc-head-escaped.md)
- [xc-head-plain](../../tcl/bigip-bq-xc-head-plain.md)
- [xc-head-quoted](../../tcl/bigip-bq-xc-head-quoted.md)
- [xc-head-rooted](../../tcl/bigip-bq-xc-head-rooted.md)
- [xc-proc-getter-contexts](../../tcl/bigip-bq-xc-proc-getter-contexts.md)
- [xc-proc-getter-events-only](../../tcl/bigip-bq-xc-proc-getter-events-only.md)
- [xc-proc-getter-no-http-profile](../../tcl/bigip-bq-xc-proc-getter-no-http-profile.md)
- [xc-proc-replacement-in-request](../../tcl/bigip-bq-xc-proc-replacement-in-request.md)
- [xc-proc-replacement-rule-init](../../tcl/bigip-bq-xc-proc-replacement-rule-init.md)
- [xc-proc-replacement-top-level](../../tcl/bigip-bq-xc-proc-replacement-top-level.md)
- [xc-switch-braced](../../tcl/bigip-bq-xc-switch-braced.md)
- [xc-switch-bracket](../../tcl/bigip-bq-xc-switch-bracket.md)
- [xc-switch-quoted](../../tcl/bigip-bq-xc-switch-quoted.md)
- [xc-wrapper-braced-subcommand](../../tcl/bigip-bq-xc-wrapper-braced-subcommand.md)
- [xc-wrapper-extra-arg](../../tcl/bigip-bq-xc-wrapper-extra-arg.md)
- [xc-wrapper-literal-data](../../tcl/bigip-bq-xc-wrapper-literal-data.md)
- [xc-wrapper-tolower](../../tcl/bigip-bq-xc-wrapper-tolower.md)
- [xc-wrapper-two-commands](../../tcl/bigip-bq-xc-wrapper-two-commands.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `experiments/name-handling/f5/requests/xc-translation-source-owners-20261014.md`:

```markdown
# BIG-IP questions: XC translation source owners

Moved on 2026-11-28 to [`evidence/bigip/questions/xc-translation-source-owners.md`](../../../../evidence/bigip/questions/xc-translation-source-owners.md), which keeps this file's original text, the answers and their evidence. BIG-IP questions are asked and answered only under `evidence/bigip/` ([how](../../../../evidence/bigip/README.md)).
```


## What the answers mean

The answers speak for themselves; no interpretation beyond them.

## Still open

Two different iRule namespaces and attachment order (replacement is global, so namespaces do not matter).
