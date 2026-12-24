# Can a proc run by `call` in a later event read a variable set in an earlier event through `upvar 1` or `uplevel 1`?

- **Status:** answered on 21.1
- **Asked by:** issue #3393 and pull request #3432 (chunk 14 of the 2.2.8 backlog), board items L14.1 and L14.2; follows [proc-upvar-frame](proc-upvar-frame.md)
- **Waiting on it:** `a_procedure_run_by_call_reads_its_callers_locals` in `rust/tcl-cli/tests/script_reads_cli_opt.rs` (pull request #3432); `connection_scope.rs` and `command_binding.rs` in `rust/tcl-compiler/src`
- **Releases wanted:** 21.x only (owner decision, 28 November 2026)

## Why it is asked

`tcl opt` deletes a variable that nothing reads. For `call p d`, where `p` reads the variable through `upvar 1 $n x`, it must
keep `set d 0`. Pull request #3432 keeps it for a `call` in the same event and in a later one, and where the proc runs a
command from a variable (`set c uplevel; $c 1 {...}`). The code assumes that all of these reach the variable.

Already measured, and not asked again: from `HTTP_REQUEST`, `upvar 1` in a called proc **writes** the handler's variable
([proc-upvar-frame](proc-upvar-frame.md)); a plain variable set in one event is readable in a later one
([BIGIP-NAME-072](bigip-name-072.md)); a computed `call` target works ([BIGIP-NAME-046](bigip-name-046.md)). The two together,
a read from a later event through a called proc, are not measured.

## What is needed

TMM, a virtual server with an HTTP profile and a pool with a live server, one `GET /`. One line per label:

| Label | Expected | Another result means |
|---|---|---|
| `req-literal` | `0`, `0` | #3393 is no miscompile in one event |
| `req-computed` | `0`, `0` | a computed target gets another frame than a literal one |
| `req-uplevel` | `0`, `0`, or a refusal at load | with a refusal, that form cannot occur and needs no care |
| `req-missing` | `1`, `can't read "x": no such variable` | the failure that the deleted `set` causes is a different one |
| `resp-literal` | `0`, `0` | a later event has another frame, and the store need not be kept for it |
| `resp-uplevel` | `0`, `0` | as `resp-literal`, for `uplevel 1` |

The expected values are what `tclsh8.4` gives with a stand-in for `call`. That is no answer: stock Tcl has no events and
no `call`. If the loader refuses the line `$c 1 {...}`, record the message, take `bnup_up` and its two calls out, and load
again.

## Procedure

```tcl
proc bnup_read {n} { upvar 1 $n x; return $x }
proc bnup_up {} { set c uplevel; $c 1 { return $bnup_d } }
when HTTP_REQUEST {
    set bnup_d 0
    log local0. "BNUP|req-literal|[catch {call bnup_read bnup_d} r]|$r"
    set q bnup_read
    log local0. "BNUP|req-computed|[catch {call $q bnup_d} r]|$r"
    log local0. "BNUP|req-uplevel|[catch {call bnup_up} r]|$r"
    log local0. "BNUP|req-missing|[catch {call bnup_read bnup_none} r]|$r"
}
when HTTP_RESPONSE {
    log local0. "BNUP|resp-literal|[catch {call bnup_read bnup_d} r]|$r"
    log local0. "BNUP|resp-uplevel|[catch {call bnup_up} r]|$r"
}
```

Run it with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md) on a lab virtual server.

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-12-24 | 21.1.0.4 build 0.0.3 | TMM traffic | All labels as expected: a proc run by `call` reaches the variables of the calling event, in a later event too | [Register answers](../lab3-2026-12-24/release-2.2.8/register-answers-2026-12-24.md) |

## What the answers mean

A variable that a called proc reads or writes through `upvar 1` is in use across events, so its assignment must stay (issue #3393).

## Still open

Other releases.
