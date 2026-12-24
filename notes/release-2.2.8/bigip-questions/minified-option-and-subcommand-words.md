# Does TMM accept the shortened words that `tcl minify` writes: `switch -g`, `lsearch -e`, `clock se`, `info ex`, `string tol`, `string le`?

- **Status:** open
- **Asked by:** chunk 14, board item L14.4; #3388
- **Waiting on it:** `tcl minify` for `f5-irules`
- **Releases wanted:** 21.x only; one release is enough

## Why it is asked

Prefixes of some subcommands are measured ([bigip-name-016](https://github.com/bitwisecook/tcl-lsp/blob/bigip-21-question-answers/evidence/bigip/questions/bigip-name-016.md)). Option words and `clock` are not. A refusal breaks minified rules and needs a new (2.2.8) issue.

## What is needed

A virtual server with the `tcp` and `http` profiles and a pool (`POOL` below) with one member that answers a GET. Read `/var/log/ltm`, and record each line and each loader message word for word. A `tclsh` result does not answer this.

## Procedure

### A, real `tcl minify` output

```tcl
when HTTP_REQUEST {set x [clock se];switch -g -- [HTTP::uri] {"/a*" {HTTP::header insert X [string tol $x]} default {HTTP::respond 200 content ok noserver}};if {[info ex x] and not ([HTTP::uri] starts_with "/b")}{log local0. "x=[string le $x]"} else {reject};if {[regexp -nocase {a} $x]}{set y [lsearch -e {a b} $x]}}
```

- **Traffic:** `curl -s http://VS/a1`, then `curl -s http://VS/c`.
- **Expected:** It loads. `/a1` reaches the pool member with a header `X:` of ten digits. `/c` is answered `ok`. Both log `x=10`.

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|

## What the answers mean

Not answered yet. A load error or `bad option` names the word that must stay whole.

## Still open

All of it.
