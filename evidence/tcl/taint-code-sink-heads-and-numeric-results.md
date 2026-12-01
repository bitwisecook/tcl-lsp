# Code-sink list heads and attacker-chosen numeric results

## Question

Does a `list`-built script run a command its first element names, so that `list-canonical` alone cannot make an `eval` safe? Does `eval`'s argument joining (`concat`) and a `"puts [list $x]"` string build the same canonical command, and does `list` quoting round-trip values that are special to the parser (`#`, `;`, newline, braces, backslash, `$`, brackets, empty, space)? Can `expr {int($x)}`, `scan %d`, `string first` and `lsearch` return a negative number, and is such a number read as an option by an external command? Does `expr {$x}` return its operand unchanged, so that an expression result is not numeric by construction? These back the code-sink and numeric-result rules of design [393](../../docs/design/registry/model/393-taint.md#code-sinks-callbacks-and-command-heads); the file does not measure the analyser.

## Assumptions

Each row used a fresh process on 2026-12-01 UTC with the exact script below on standard input, no command-line arguments, `LC_ALL=C` and a working directory holding `evil.tcl` (one line: `puts SOURCED-EVIL`) and `lines.txt` (three lines `l1`, `l2`, `l3`). `TAIL_NEGATIVE_OPTION` runs the system `tail`, which reads `-1` as "the last line". The Tcl rows are the session's reference `tclsh` builds; the Jim row is the pinned oracle built by `scripts/dev/ensure-jim-oracle.sh` at the revision in `rust/tcl-test-support/jim-reference.txt`. Other inherited environment details: Not recorded. Only Linux was run.

## Script

```tcl-visible
proc row {name script} {
    set code [catch {uplevel #0 $script} result]
    puts [list $name $code $result]
}
puts [list VERSION [info patchlevel]]
set c source
row LIST_HEAD_CHOSEN {eval [list $c evil.tcl]}
set x "a b"
row EVAL_ARGS_CONCAT {concat puts [list $x]}
row EVAL_STRING_LIST {string equal "puts [list $x]" [concat puts [list $x]]}
foreach v [list "#c" "a;b" "a\nb" "\}" "\{" "\\" "\$y" {[exit 3]} "" " "] {
    set script "list [list $v]"
    row [list LIST_ROUNDTRIP [string map {"\n" \\n} $v]] {expr {[lindex [eval $script] 0] eq $v}}
}
set x -1
row INT_NEGATIVE {expr {int($x)}}
row TAIL_NEGATIVE_OPTION {exec tail [expr {int($x)}] lines.txt}
row SCAN_D_NEGATIVE {scan $x %d n; set n}
row STRING_FIRST_MISSING {string first z abc}
row LSEARCH_MISSING {lsearch {a b} z}
row EXPR_IDENTITY {expr {"abc;rm"}}
set x "1;rm"
row EXPR_IDENTITY_VAR {expr {$x}}
row EXPR_PLUS_STRING {expr {$x + 0}}
set x " 0x10 "
row EXPR_PLUS_SPACED {expr {$x + 0}}
```

## Results

### Tcl 8.4.20

- Launch argv: `tclsh8.4`
- Input channel: standard input.
- Command-line arguments: none.
- Exit status: 0
- Standard output:

```text-visible
VERSION 8.4.20
SOURCED-EVIL
LIST_HEAD_CHOSEN 0 {}
EVAL_ARGS_CONCAT 0 {puts {a b}}
EVAL_STRING_LIST 0 1
{LIST_ROUNDTRIP #c} 0 1
{LIST_ROUNDTRIP {a;b}} 0 1
{LIST_ROUNDTRIP {a\nb}} 0 1
{LIST_ROUNDTRIP \}} 0 1
{LIST_ROUNDTRIP \{} 0 1
{LIST_ROUNDTRIP \\} 0 1
{LIST_ROUNDTRIP {$y}} 0 1
{LIST_ROUNDTRIP {[exit 3]}} 0 1
{LIST_ROUNDTRIP {}} 0 1
{LIST_ROUNDTRIP { }} 0 1
INT_NEGATIVE 0 -1
TAIL_NEGATIVE_OPTION 0 l3
SCAN_D_NEGATIVE 0 -1
STRING_FIRST_MISSING 0 -1
LSEARCH_MISSING 0 -1
EXPR_IDENTITY 0 {abc;rm}
EXPR_IDENTITY_VAR 0 {1;rm}
EXPR_PLUS_STRING 1 {can't use non-numeric string as operand of "+"}
EXPR_PLUS_SPACED 0 16
```

- Standard error: empty

### Tcl 8.5.19

- Launch argv: `tclsh8.5`
- Input channel: standard input.
- Command-line arguments: none.
- Exit status: 0
- Standard output:

```text-visible
VERSION 8.5.19
SOURCED-EVIL
LIST_HEAD_CHOSEN 0 {}
EVAL_ARGS_CONCAT 0 {puts {a b}}
EVAL_STRING_LIST 0 1
{LIST_ROUNDTRIP #c} 0 1
{LIST_ROUNDTRIP {a;b}} 0 1
{LIST_ROUNDTRIP {a\nb}} 0 1
{LIST_ROUNDTRIP \}} 0 1
{LIST_ROUNDTRIP \{} 0 1
{LIST_ROUNDTRIP \\} 0 1
{LIST_ROUNDTRIP {$y}} 0 1
{LIST_ROUNDTRIP {[exit 3]}} 0 1
{LIST_ROUNDTRIP {}} 0 1
{LIST_ROUNDTRIP { }} 0 1
INT_NEGATIVE 0 -1
TAIL_NEGATIVE_OPTION 0 l3
SCAN_D_NEGATIVE 0 -1
STRING_FIRST_MISSING 0 -1
LSEARCH_MISSING 0 -1
EXPR_IDENTITY 0 {abc;rm}
EXPR_IDENTITY_VAR 0 {1;rm}
EXPR_PLUS_STRING 1 {can't use non-numeric string as operand of "+"}
EXPR_PLUS_SPACED 0 16
```

- Standard error: empty

### Tcl 8.6.18

- Launch argv: `tclsh8.6`
- Input channel: standard input.
- Command-line arguments: none.
- Exit status: 0
- Standard output:

```text-visible
VERSION 8.6.18
SOURCED-EVIL
LIST_HEAD_CHOSEN 0 {}
EVAL_ARGS_CONCAT 0 {puts {a b}}
EVAL_STRING_LIST 0 1
{LIST_ROUNDTRIP #c} 0 1
{LIST_ROUNDTRIP {a;b}} 0 1
{LIST_ROUNDTRIP {a\nb}} 0 1
{LIST_ROUNDTRIP \}} 0 1
{LIST_ROUNDTRIP \{} 0 1
{LIST_ROUNDTRIP \\} 0 1
{LIST_ROUNDTRIP {$y}} 0 1
{LIST_ROUNDTRIP {[exit 3]}} 0 1
{LIST_ROUNDTRIP {}} 0 1
{LIST_ROUNDTRIP { }} 0 1
INT_NEGATIVE 0 -1
TAIL_NEGATIVE_OPTION 0 l3
SCAN_D_NEGATIVE 0 -1
STRING_FIRST_MISSING 0 -1
LSEARCH_MISSING 0 -1
EXPR_IDENTITY 0 {abc;rm}
EXPR_IDENTITY_VAR 0 {1;rm}
EXPR_PLUS_STRING 1 {can't use non-numeric string as operand of "+"}
EXPR_PLUS_SPACED 0 16
```

- Standard error: empty

### Tcl 9.0.4

- Launch argv: `tclsh9.0`
- Input channel: standard input.
- Command-line arguments: none.
- Exit status: 0
- Standard output:

```text-visible
VERSION 9.0.4
SOURCED-EVIL
LIST_HEAD_CHOSEN 0 {}
EVAL_ARGS_CONCAT 0 {puts {a b}}
EVAL_STRING_LIST 0 1
{LIST_ROUNDTRIP #c} 0 1
{LIST_ROUNDTRIP {a;b}} 0 1
{LIST_ROUNDTRIP {a\nb}} 0 1
{LIST_ROUNDTRIP \}} 0 1
{LIST_ROUNDTRIP \{} 0 1
{LIST_ROUNDTRIP \\} 0 1
{LIST_ROUNDTRIP {$y}} 0 1
{LIST_ROUNDTRIP {[exit 3]}} 0 1
{LIST_ROUNDTRIP {}} 0 1
{LIST_ROUNDTRIP { }} 0 1
INT_NEGATIVE 0 -1
TAIL_NEGATIVE_OPTION 0 l3
SCAN_D_NEGATIVE 0 -1
STRING_FIRST_MISSING 0 -1
LSEARCH_MISSING 0 -1
EXPR_IDENTITY 0 {abc;rm}
EXPR_IDENTITY_VAR 0 {1;rm}
EXPR_PLUS_STRING 1 {cannot use non-numeric string "1;rm" as left operand of "+"}
EXPR_PLUS_SPACED 0 16
```

- Standard error: empty

### Tcl 9.1.0

- Launch argv: `tclsh9.1`
- Input channel: standard input.
- Command-line arguments: none.
- Exit status: 0
- Standard output:

```text-visible
VERSION 9.1.0
SOURCED-EVIL
LIST_HEAD_CHOSEN 0 {}
EVAL_ARGS_CONCAT 0 {puts {a b}}
EVAL_STRING_LIST 0 1
{LIST_ROUNDTRIP #c} 0 1
{LIST_ROUNDTRIP {a;b}} 0 1
{LIST_ROUNDTRIP {a\nb}} 0 1
{LIST_ROUNDTRIP \}} 0 1
{LIST_ROUNDTRIP \{} 0 1
{LIST_ROUNDTRIP \\} 0 1
{LIST_ROUNDTRIP {$y}} 0 1
{LIST_ROUNDTRIP {[exit 3]}} 0 1
{LIST_ROUNDTRIP {}} 0 1
{LIST_ROUNDTRIP { }} 0 1
INT_NEGATIVE 0 -1
TAIL_NEGATIVE_OPTION 0 l3
SCAN_D_NEGATIVE 0 -1
STRING_FIRST_MISSING 0 -1
LSEARCH_MISSING 0 -1
EXPR_IDENTITY 0 {abc;rm}
EXPR_IDENTITY_VAR 0 {1;rm}
EXPR_PLUS_STRING 1 {cannot use non-numeric string "1;rm" as left operand of "+"}
EXPR_PLUS_SPACED 0 16
```

- Standard error: empty

### Jim 0.84-15-g2f8e155

- Launch argv: `jimsh`
- Input channel: standard input.
- Command-line arguments: none.
- Exit status: 0
- Standard output:

```text-visible
VERSION 0.84-15-g2f8e155
SOURCED-EVIL
LIST_HEAD_CHOSEN 0 {}
EVAL_ARGS_CONCAT 0 {puts {a b}}
EVAL_STRING_LIST 0 1
{LIST_ROUNDTRIP #c} 0 1
{LIST_ROUNDTRIP {a;b}} 0 1
{LIST_ROUNDTRIP {a\nb}} 0 1
{LIST_ROUNDTRIP \}} 0 1
{LIST_ROUNDTRIP \{} 0 1
LIST_ROUNDTRIP\ \\\\ 0 1
{LIST_ROUNDTRIP {$y}} 0 1
{LIST_ROUNDTRIP {[exit 3]}} 0 1
{LIST_ROUNDTRIP {}} 0 1
{LIST_ROUNDTRIP { }} 0 1
INT_NEGATIVE 0 -1
TAIL_NEGATIVE_OPTION 0 l3
SCAN_D_NEGATIVE 0 -1
STRING_FIRST_MISSING 0 -1
LSEARCH_MISSING 0 -1
EXPR_IDENTITY 0 {abc;rm}
EXPR_IDENTITY_VAR 0 {1;rm}
EXPR_PLUS_STRING 1 {expected floating-point number but got "1;rm"}
EXPR_PLUS_SPACED 0 16
```

- Standard error: empty
