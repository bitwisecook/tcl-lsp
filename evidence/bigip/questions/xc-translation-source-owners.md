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

Status: unanswered. Generic C Tcl and Jim mock-getter results establish word grammar only. They do not establish these appliance behaviors. Record original appliance results in answer documents on the `work` branch, with exact version, rule/profile/traffic context, full source, commands, stdout/logs/errors, worker identity and capture file checksums. Preserve failed install and execution attempts. Do not replace missing evidence with C/Jim expectations.

The translator supplies conditional authored source advice. Its planned shared owners require complete original source and selected descriptors; separate appliance entry, command holder and successful effects remain obligations. These questions determine where an appliance-specific naming policy can later be admitted.

## Command heads and replacement

For a lab HTTP virtual server, compare an ordinary `[HTTP::path]` getter with static quoted, braced, escaped and rooted command heads: `["HTTP::path"]`, `[{HTTP::path}]`, `[HTTP\x3a\x3apath]`, `[::HTTP::path]`. Install each rule independently; record configuration acceptance separately from traffic-time result. Preserve the request path and response/log output for each case. Do not assume static lexical equivalence establishes TMM dispatch equivalence.

In a separate disposable rule, determine whether declaring `proc HTTP::path {} {return /replacement}` is accepted and where the procedure is published. Compare defining it before an HTTP_REQUEST handler, inside RULE_INIT, and inside HTTP_REQUEST before a subsequent getter. Record rule namespace, worker context, lookup outcome and exact errors. If a declaration is rejected, that result is the answer; do not substitute another mechanism and mark it equivalent.

Where supported, compare the same getter source text before and after an actual replacement, and from two different iRule namespaces. Identify whether rule/profile attachment order changes lookup. Changes to reported labels alone are not replacement evidence.

## Wrapper and original operand semantics

Compare `[string tolower [HTTP::path]]`, `[string {tolower} [HTTP::path]]`, and `[string tolower {[HTTP::path]}]` under the same HTTP request. The third case is a separate literal-data control; record its original output instead of predicting it. Compare a getter plus an extra argument and a bracket body containing two commands; preserve exact failure stage and completion/error tuple if available.

For a `switch` subject, compare an executable `[HTTP::path]`, quoted `"[HTTP::path]"`, and braced `{[HTTP::path]}`. Use distinguishable arm outputs so the observed match identifies whether the subject substituted. Keep rule install acceptance, selected arm and traffic-time getter availability separate.

## Nested namespace and source availability

Determine whether an iRule procedure can access HTTP getters when invoked from HTTP_REQUEST, from RULE_INIT, and from an event where the getter is unavailable. Keep the procedure source unchanged and record actual invocation namespace and context. Repeat a method/host getter with the applicable HTTP profile present and absent; report load/compile availability separately from runtime command presence.

## Class operands

With one disposable string data group, compare `class match [HTTP::method] equals group_name`, `class match [IP::client_addr] equals group_name`, a literal `{[HTTP::method]}` operand, and a group whose authored name contains `HTTP::method`. Observe the actual operand and result. A substring elsewhere in a command cannot establish a getter invocation.

## Result format

For every question include a unique case id, exact original source and source checksum, BIG-IP version/build, iRule and virtual/profile names, install acceptance, traffic input, observed worker/log output, return/error details and cleanup commands. Attach raw files and retain them on the branch. State unsupported commands and unobserved contexts explicitly. Run no `tcltest` here unless the actual appliance interpreter and matching original `tcltest.tcl`/`init.tcl` are available and identified.
```


## What the answers mean

The answers speak for themselves; no interpretation beyond them.

## Still open

Nothing for 21.x: a replacement is global to the TMM interpreter, so rule namespaces and attachment order do not change lookup ([tmm-command-shadowing](tmm-command-shadowing.md)).
