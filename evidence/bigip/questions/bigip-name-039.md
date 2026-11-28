# BIGIP-NAME-039: Does the unbraced scanner stop before a byte above 0x7f?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-039
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

`VarSyntax::name_allows_high_bytes` is false for every Tcl-family grammar including `GRAMMAR_F5_TCL`, so the lexer stops; the tmsh-hosted contexts were measured consuming Latin-1 letters, which no grammar value models.

## What is needed

Does the unbraced scanner stop before a byte above 0x7f?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM RULE_INIT | Differs from the tclsh 8.4.13 control in `unbr` (F5 `0\|0 53484f5254e9`, control `0\|0 46554c4c`) | [check-039-tmm](../../tcl/bigip-bq-check-039-tmm.md) · [check-039-cli](../../tcl/bigip-bq-check-039-cli.md) · [check-039-iapp](../../tcl/bigip-bq-check-039-iapp.md) · [check-039-icall](../../tcl/bigip-bq-check-039-icall.md) · [check-039-tclsh84](../../tcl/bigip-bq-check-039-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | cli script | Every label matches the tclsh 8.4.13 control. | [check-039-tmm](../../tcl/bigip-bq-check-039-tmm.md) · [check-039-cli](../../tcl/bigip-bq-check-039-cli.md) · [check-039-iapp](../../tcl/bigip-bq-check-039-iapp.md) · [check-039-icall](../../tcl/bigip-bq-check-039-icall.md) · [check-039-tclsh84](../../tcl/bigip-bq-check-039-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iApp | Every label matches the tclsh 8.4.13 control. | [check-039-tmm](../../tcl/bigip-bq-check-039-tmm.md) · [check-039-cli](../../tcl/bigip-bq-check-039-cli.md) · [check-039-iapp](../../tcl/bigip-bq-check-039-iapp.md) · [check-039-icall](../../tcl/bigip-bq-check-039-icall.md) · [check-039-tclsh84](../../tcl/bigip-bq-check-039-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iCall | Every label matches the tclsh 8.4.13 control. | [check-039-tmm](../../tcl/bigip-bq-check-039-tmm.md) · [check-039-cli](../../tcl/bigip-bq-check-039-cli.md) · [check-039-iapp](../../tcl/bigip-bq-check-039-iapp.md) · [check-039-icall](../../tcl/bigip-bq-check-039-icall.md) · [check-039-tclsh84](../../tcl/bigip-bq-check-039-tclsh84.md) |

All evidence files for this question:

- [check-039-cli](../../tcl/bigip-bq-check-039-cli.md)
- [check-039-iapp](../../tcl/bigip-bq-check-039-iapp.md)
- [check-039-icall](../../tcl/bigip-bq-check-039-icall.md)
- [check-039-tclsh84](../../tcl/bigip-bq-check-039-tclsh84.md)
- [check-039-tmm](../../tcl/bigip-bq-check-039-tmm.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-039:

````markdown
#### BIGIP-NAME-039 — Non-ASCII bytes after an unbraced `$name`

- **Question.** Does the unbraced scanner stop before a byte above 0x7f?
- **Why the toolchain needs it.** `VarSyntax::name_allows_high_bytes` is false for every Tcl-family grammar including `GRAMMAR_F5_TCL`, so the lexer stops; the tmsh-hosted contexts were measured consuming Latin-1 letters, which no grammar value models.
- **Environments.** TMM `RULE_INIT` (complete body below); tmsh cli script, iApp implementation and iCall with the §2 wrappers and the same `bnc_id` / `bnc_obs` lines, global mode.
- **Already on record.** Build 0.0.26: TMM stops before `e9` (result is the short variable plus the byte); tmsh, iApp and iCall consume `e9` and read the long name (`evidence/tcl/bigip-r2286m-lexical-format-unbraced.md`, `bigip-r2286p-lexical-format-unbraced.md`).
- **Note.** `53484f5254e9` is `SHORT` followed by the byte; `46554c4c` is `FULL`.

```tcl
when RULE_INIT {
    set bnc_id BIGIP-NAME-039
    set bnc_obs {
        def  {set bnq39 SHORT; set n bnq39[binary format H* e9]; set $n FULL; list}
        unbr {set n bnq39[binary format H* e9]; set c [catch {subst "\$$n"} m]; binary scan $m H* h; list $c $h}
        brcd {set n bnq39[binary format H* e9]; set c [catch {subst "\${$n}"} m]; binary scan $m H* h; list $c $h}
    }
    set bnc_w {foreach n [namespace children :: ::bnq*] {namespace delete $n}; foreach c [info commands ::bnq*] {rename $c {}}; foreach v [info vars ::bnq*] {catch {unset $v}}}
    catch {uplevel #0 $bnc_w}
    foreach {bnc_l bnc_s} $bnc_obs {
        set bnc_rc [catch {uplevel #0 $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
        log local0. "BNC|$bnc_id|tmm[TMM::cmp_unit]|$bnc_l|$bnc_rc|$bnc_r"
    }
    catch {uplevel #0 $bnc_w}
}
```

| Label | Tcl 8.4 (`rc`, result) | Basis | Tcl 8.6 / 9.0 |
|---|---|---|---|
| `def` | `0`, empty | S | same |
| `unbr` | `0`, `0 53484f5254e9` if the scanner stops (as `VarSyntax::Tcl` models), `0 46554c4c` if it consumes the byte | to be confirmed with tclsh8.4 (8.4 uses the C library `isalnum`, so the answer may depend on the locale) | to be recorded |
| `brcd` | `0` `0 46554c4c` | S | same |

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |

### 4.6 Procedure naming
````


## What the answers mean

Differs from the 8.4.13 control in: TMM RULE_INIT: unbr. Per the owner's 2026-11-28 decision the F5 measurement wins; the differences are F5 (or 8.4.6) behaviour. TMM alone ends a `$name` at the first non-ASCII byte; scriptd matches stock ([f5-tcl-quirk-origins](f5-tcl-quirk-origins.md)).

## Still open

Nothing for 21.x.
