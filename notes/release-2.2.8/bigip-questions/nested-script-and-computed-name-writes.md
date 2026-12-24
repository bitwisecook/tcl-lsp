# Which variable do a nested script, a computed `foreach` name and a computed `upvar` element write in a proc on TMM?

- **Status:** open
- **Asked by:** chunk 01, LAB; #3271, #3272
- **Waiting on it:** PR #3419; `claude/2.2.8-01-3272`
- **Releases wanted:** 21.x only; one release is enough

## Why it is asked

Everything was run on tclsh 8.4 to 9.1. TMM's Tcl 8.4 is assumed to do the same. `rust` rewrites `computed` to `return 41`.

## What is needed

A virtual server with the `tcp` and `http` profiles; no pool is needed. Read `/var/log/ltm`, and record each line and each loader message word for word. A `tclsh` result does not answer this.

## Procedure

### A

```tcl
proc nested {} { set n 41; set r [if {1} {set n 5}]; return "$n $r" }
proc computed {v} { set m 41; foreach $v {1 2} {}; return $m }
proc element {i} { set a(x) 1; upvar 0 a($i) k; set k 7; return $a(x) }
when HTTP_REQUEST {
    HTTP::respond 200 content "[call nested] [call computed m] [call element x]\n"
}
```

- **Traffic:** One GET: `curl -s http://VS/`.
- **Expected:** The response body is `5 5 2 7`.

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|

## What the answers mean

Not answered yet. Another result means that iRules need their own case. Both changes only make the optimiser leave more code alone, so nothing wrong ships either way.

## Still open

All of it.
