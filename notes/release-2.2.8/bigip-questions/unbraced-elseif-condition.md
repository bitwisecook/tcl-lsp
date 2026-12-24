# When is an unbraced `elseif $x==1` condition substituted: before the first test, or when it is reached?

- **Status:** open
- **Asked by:** chunk 08, LAB; #3340
- **Waiting on it:** PR #3438; the design page for `if` lowering
- **Releases wanted:** 21.x only; one release is enough

## Why it is asked

#3438 assumes the order of tclsh 8.4.20: every word is substituted before `if` runs.

## What is needed

A virtual server with the `tcp` and `http` profiles and a pool (`POOL` below) with one member that answers a GET. Read `/var/log/ltm`, and record each line and each loader message word for word. A `tclsh` result does not answer this.

## Procedure

### A

```tcl
when HTTP_REQUEST {
    set x 0
    if {[set x 1] == 5} { log local0. "LABELIF a" } elseif $x==1 { log local0. "LABELIF yes" } else { log local0. "LABELIF no" }
}
```

- **Traffic:** One GET: `curl -s -o /dev/null -w '%{http_code}\n' http://VS/`.
- **Expected:** `LABELIF no`.

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|

## What the answers mean

Not answered yet. `LABELIF yes` means that TMM reads the word late. The fix stays safe, because it leaves such an `if` as written, but the design page needs a note for iRules.

## Still open

All of it.
