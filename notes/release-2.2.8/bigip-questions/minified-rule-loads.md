# Does the rule loader accept a minified iRule: `proc p {n}{…}` with no space, and `};when` on one line?

- **Status:** open
- **Asked by:** chunk 14, board item L14.3; #3352 (closed by #3388)
- **Waiting on it:** `tcl minify` for `f5-irules`; the minifier size search
- **Releases wanted:** 21.x only; one release is enough

## Why it is asked

`tcl minify` writes both forms. Nothing on a device covers either: only `if {1}{…}` inside a handler is measured. If the loader refuses them, every minified iRule that has a `proc`, or two top-level declarations, fails to load, and that needs a new (2.2.8) issue.

## What is needed

A virtual server with the `tcp` and `http` profiles and a pool (`POOL` below) with one member that answers a GET. Load each rule through `tmsh load sys config merge` and through REST. Read `/var/log/ltm`, and record each line and each loader message word for word. A `tclsh` result does not answer this.

## Procedure

### A, one handler

```tcl
when HTTP_REQUEST {log local0. "LABMIN a1";log local0. "LABMIN a2"}
```

- **Traffic:** One GET: `curl -s -o /dev/null -w '%{http_code}\n' http://VS/`.
- **Expected:** Loads. Logs `LABMIN a1`, then `LABMIN a2`.

### B, two handlers on one line

```tcl
when CLIENT_ACCEPTED {set d 0};when HTTP_REQUEST {log local0. "LABMIN b $d"}
```

- **Traffic:** One GET: `curl -s -o /dev/null -w '%{http_code}\n' http://VS/`.
- **Expected:** Loads. Logs `LABMIN b 0`.

### C, a proc with no space before its body

```tcl
proc p {n}{upvar 1 $n x;log local0. "LABMIN c $x"}
when HTTP_REQUEST {set d 0;call p d}
```

- **Traffic:** One GET: `curl -s -o /dev/null -w '%{http_code}\n' http://VS/`.
- **Expected:** Loads. Logs `LABMIN c 0`.

### D, real `tcl minify` output with both forms

```tcl
proc p {n}{upvar 1 $n x;log local0. "LABMIN d $x"};when HTTP_REQUEST {set d 0;call p d};when HTTP_RESPONSE {call p d}
```

- **Traffic:** One GET: `curl -s -o /dev/null -w '%{http_code}\n' http://VS/`.
- **Expected:** Loads. Logs `LABMIN d 0` twice.

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|

## What the answers mean

Not answered yet. A refusal of B means that the minifier must put a newline, not `;`, between declarations. A refusal of C means that it must keep the space before a proc body. Record the loader's text for each refusal.

## Still open

All of it.
