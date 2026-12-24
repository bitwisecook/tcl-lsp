# Does `incr` overflow differently when `foreach`, not `set`, stored the number?

- **Status:** answered 2026-12-24
- **Asked by:** chunk 03, LAB-03.1; #3240
- **Waiting on it:** PR #3428
- **Releases wanted:** 21.x only; one release is enough

## Why it is asked

#3428 stops packing integer `set` statements into a `foreach` for Tcl 8.4, because tclsh 8.4.20 then gives another result. iRules are treated as 8.4. `rust` today rewrites `one` into `two`.

## What is needed

A virtual server with the `tcp` and `http` profiles; no pool is needed. Read `/var/log/ltm`, and record each line and each loader message word for word. A `tclsh` result does not answer this.

## Procedure

### A

```tcl
proc one {} { set a x; set b y; set n 9223372036854775807; eval {incr n 1}; return $n }
proc two {} { foreach {a b n} {x y 9223372036854775807} {break}; eval {incr n 1}; return $n }
proc three {} { set a x; set b y; set n 1; eval {incr n 2147483647}; return $n }
proc four {} { foreach {a b n} {x y 1} {break}; eval {incr n 2147483647}; return $n }
when HTTP_REQUEST {
    HTTP::respond 200 content "[call one] [call two] [call three] [call four]\n"
}
```

- **Traffic:** `curl -s http://VS/`, twice.
- **Expected:** The body is `0 -8 -2147483648 2147483648` both times.

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-12-24 | 21.1.0.4 build 0.0.3 | lab3, TMM, virtual server with `tcp` and `http`, SNAT automap | The body is `-9223372036854775808 -9223372036854775808 2147483648 2147483648`, both times | Run by chunk 00; the lines are quoted here |

## What the answers mean

**Not as expected.** TMM adds in 64 bits in all four procs, and it makes no difference whether `set` or `foreach` stored the number. Stock Tcl 8.4 gives `0 -8 -2147483648 2147483648`. So #3240 cannot happen in an iRule, and the 32-bit `incr` wrap of Tcl 8.4 must not be used for `f5-irules`.

## Still open

Nothing.
