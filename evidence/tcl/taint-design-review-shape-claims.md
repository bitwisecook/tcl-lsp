# Taint design review: list, container, path, format, regexp and subst claims

## Question

Each row tests one claim the taint design 393 makes or relies on, where a wrong claim would hide an injection: whether `file normalize` of a `~`-led path and `file join` of a `./`-led argument can begin with `|`; whether a `list`-built script still runs a script element through the command it names (`if`), and whether a leading `#` element turns the rest into a comment through the list's string form; whether a list string with no LF or leading `|` can have such elements; whether a non-literal `dict create` key overwrites a literal key; whether `format %c`, `format %.0s`, the `concat` command and `string map` can produce a `|` lead from non-`|` parts; whether `expr` with `?:` returns its string operand; whether `(?n)`, alternation, a `-` in a class and a `\x7c` escape defeat an "anchored class" validator; whether a `regsub`-quoted pattern can still be read as a switch; whether `file normalize /./evil.com` keeps a `//` lead; and which `subst` switch sets run a command inside `$a([…])`. They back *Review of 1 December 2026* in design [393](../../docs/design/registry/model/393-taint.md#review-of-1-december-2026-unsound-rules). The file does not measure the analyser.

## Assumptions

Each row used a fresh process on 2026-12-01 UTC with the exact script below on standard input, no command-line arguments, `LC_ALL=C` and `HOME` set to `|echo pwned` (the literal characters), so that `~` expands to a `|`-led directory; that directory did not exist. The script uses no `{*}`, `dict` or `string cat` outside rows that need them, so Tcl 8.4 runs every other row; rows using `dict` fail on 8.4 for that reason. The `SUBST_RAN` rows report whether the command inside `$a([…])` ran, whatever `subst` then returned. The Tcl rows are the session's reference `tclsh` builds; the Jim row is the pinned oracle built by `scripts/dev/ensure-jim-oracle.sh` at the revision in `rust/tcl-test-support/jim-reference.txt`. Other inherited environment details: Not recorded. Only Linux was run; BIG-IP was not run.

## Script

```tcl-visible
proc row {name script} {
    set code [catch {uplevel #0 $script} result]
    puts [list $name $code [string map [list \n \\n] $result]]
}
puts [list VERSION [info patchlevel]]
row TILDE_NORMALIZE_LEAD {string index [file normalize ~/x] 0}
row TILDE_JOIN_LEAD {string index [file join [file normalize ~] y] 0}
row DOTSLASH_JOIN {file join ./|x}
row DOTSLASH_JOIN_TWO {file join ./|x y}
set ::x {set ::hit LIST-IF}
row LIST_IF_BODY {set ::hit {}; eval [list if 1 $::x]; set ::hit}
row LIST_LEADING_HASH {list #x "\nset ::hit HASH\n"}
row LIST_LEADING_HASH_RUNS {set ::hit {}; eval [list #x "\nset ::hit HASH\n"]; set ::hit}
row LIST_LEADING_HASH_STRING_RUNS {set ::hit {}; catch {eval "[list #x "\nset ::hit HASH\n"] "}; set ::hit}
set ::l "a\\nb \\174echo\\040pwned"
row CONTAINER_LF {string first \n $::l}
row ELEMENT_LF {string first \n [lindex $::l 0]}
row ELEMENT_PIPE_LEAD {string index [lindex $::l 1] 0}
row DICT_KEY_OVERWRITE {set k cmd; dict get [dict create cmd /tmp/safe $k {|echo pwned}] cmd}
row FORMAT_C_PIPE {format %c 124}
row FORMAT_PRECISION {format {%.0s%s} /safe/ |x}
row CONCAT_TRIM {concat " " |x}
row STRING_MAP_LEAD {string map [list / |x] /tmp}
row EXPR_TERNARY {expr {1 ? "; rm" : 0}}
row REGEXP_EMBEDDED_N {regexp {(?n)^[a-z]+$} "abc\nrm -rf"}
row REGEXP_ALTERNATION {regexp {^[a-z]+$|;} "abc;rm -rf /"}
row REGEXP_CLASS_DASH {regexp {^[a-z0-9-]+$} -rf}
row REGEXP_CLASS_ESCAPE_PIPE {regexp {^[a-z\x7c]+$} |ls}
row REGEX_LITERAL_DASH {set q [regsub -all {[][{}()*+?.\\^$|]} -about {\\&}]; list $q [regexp $q x m]}
row NORMALIZE_DOT_SLASH {file normalize /./evil.com}
set ::a(x) 1
set ::t {$a([set ::ran CMD-IN-VAR])}
foreach sw {{} -nocommands -novariables {-nocommands -novariables} -backslashes -commands -variables} {
    set ::ran {}
    catch {eval [linsert $sw 0 subst] [list $::t]}
    puts [list SUBST_RAN $sw [expr {$::ran ne {}}]]
}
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
TILDE_NORMALIZE_LEAD 0 |
TILDE_JOIN_LEAD 0 |
DOTSLASH_JOIN 0 ./|x
DOTSLASH_JOIN_TWO 0 ./|x/y
LIST_IF_BODY 0 LIST-IF
LIST_LEADING_HASH 0 {#x {\nset ::hit HASH\n}}
LIST_LEADING_HASH_RUNS 1 {invalid command name "#x"}
LIST_LEADING_HASH_STRING_RUNS 0 HASH
CONTAINER_LF 0 -1
ELEMENT_LF 0 1
ELEMENT_PIPE_LEAD 0 |
DICT_KEY_OVERWRITE 1 {invalid command name "dict"}
FORMAT_C_PIPE 0 |
FORMAT_PRECISION 0 |x
CONCAT_TRIM 0 |x
STRING_MAP_LEAD 0 |xtmp
EXPR_TERNARY 0 {; rm}
REGEXP_EMBEDDED_N 0 1
REGEXP_ALTERNATION 0 1
REGEXP_CLASS_DASH 0 1
REGEXP_CLASS_ESCAPE_PIPE 0 1
REGEX_LITERAL_DASH 0 {-about {0 {}}}
NORMALIZE_DOT_SLASH 0 /evil.com
SUBST_RAN {} 1
SUBST_RAN -nocommands 1
SUBST_RAN -novariables 1
SUBST_RAN {-nocommands -novariables} 0
SUBST_RAN -backslashes 0
SUBST_RAN -commands 0
SUBST_RAN -variables 0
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
TILDE_NORMALIZE_LEAD 0 /
TILDE_JOIN_LEAD 0 /
DOTSLASH_JOIN 0 ./|x
DOTSLASH_JOIN_TWO 0 ./|x/y
LIST_IF_BODY 0 LIST-IF
LIST_LEADING_HASH 0 {{#x} {\nset ::hit HASH\n}}
LIST_LEADING_HASH_RUNS 1 {invalid command name "#x"}
LIST_LEADING_HASH_STRING_RUNS 0 {}
CONTAINER_LF 0 -1
ELEMENT_LF 0 1
ELEMENT_PIPE_LEAD 0 |
DICT_KEY_OVERWRITE 0 {|echo pwned}
FORMAT_C_PIPE 0 |
FORMAT_PRECISION 0 |x
CONCAT_TRIM 0 |x
STRING_MAP_LEAD 0 |xtmp
EXPR_TERNARY 0 {; rm}
REGEXP_EMBEDDED_N 0 1
REGEXP_ALTERNATION 0 1
REGEXP_CLASS_DASH 0 1
REGEXP_CLASS_ESCAPE_PIPE 0 1
REGEX_LITERAL_DASH 0 {-about {0 {}}}
NORMALIZE_DOT_SLASH 0 //evil.com
SUBST_RAN {} 1
SUBST_RAN -nocommands 1
SUBST_RAN -novariables 1
SUBST_RAN {-nocommands -novariables} 0
SUBST_RAN -backslashes 0
SUBST_RAN -commands 0
SUBST_RAN -variables 0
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
TILDE_NORMALIZE_LEAD 0 /
TILDE_JOIN_LEAD 0 /
DOTSLASH_JOIN 0 ./|x
DOTSLASH_JOIN_TWO 0 ./|x/y
LIST_IF_BODY 0 LIST-IF
LIST_LEADING_HASH 0 {{#x} {\nset ::hit HASH\n}}
LIST_LEADING_HASH_RUNS 1 {invalid command name "#x"}
LIST_LEADING_HASH_STRING_RUNS 0 {}
CONTAINER_LF 0 -1
ELEMENT_LF 0 1
ELEMENT_PIPE_LEAD 0 |
DICT_KEY_OVERWRITE 0 {|echo pwned}
FORMAT_C_PIPE 0 |
FORMAT_PRECISION 0 |x
CONCAT_TRIM 0 |x
STRING_MAP_LEAD 0 |xtmp
EXPR_TERNARY 0 {; rm}
REGEXP_EMBEDDED_N 0 1
REGEXP_ALTERNATION 0 1
REGEXP_CLASS_DASH 0 1
REGEXP_CLASS_ESCAPE_PIPE 0 1
REGEX_LITERAL_DASH 0 {-about {0 {}}}
NORMALIZE_DOT_SLASH 0 //evil.com
SUBST_RAN {} 1
SUBST_RAN -nocommands 1
SUBST_RAN -novariables 1
SUBST_RAN {-nocommands -novariables} 0
SUBST_RAN -backslashes 0
SUBST_RAN -commands 0
SUBST_RAN -variables 0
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
TILDE_NORMALIZE_LEAD 0 /
TILDE_JOIN_LEAD 0 /
DOTSLASH_JOIN 0 ./|x
DOTSLASH_JOIN_TWO 0 ./|x/y
LIST_IF_BODY 0 LIST-IF
LIST_LEADING_HASH 0 {{#x} {\nset ::hit HASH\n}}
LIST_LEADING_HASH_RUNS 1 {invalid command name "#x"}
LIST_LEADING_HASH_STRING_RUNS 0 {}
CONTAINER_LF 0 -1
ELEMENT_LF 0 1
ELEMENT_PIPE_LEAD 0 |
DICT_KEY_OVERWRITE 0 {|echo pwned}
FORMAT_C_PIPE 0 |
FORMAT_PRECISION 0 |x
CONCAT_TRIM 0 |x
STRING_MAP_LEAD 0 |xtmp
EXPR_TERNARY 0 {; rm}
REGEXP_EMBEDDED_N 0 1
REGEXP_ALTERNATION 0 1
REGEXP_CLASS_DASH 0 1
REGEXP_CLASS_ESCAPE_PIPE 0 1
REGEX_LITERAL_DASH 0 {-about {0 {}}}
NORMALIZE_DOT_SLASH 0 //evil.com
SUBST_RAN {} 1
SUBST_RAN -nocommands 1
SUBST_RAN -novariables 1
SUBST_RAN {-nocommands -novariables} 0
SUBST_RAN -backslashes 0
SUBST_RAN -commands 0
SUBST_RAN -variables 0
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
TILDE_NORMALIZE_LEAD 0 /
TILDE_JOIN_LEAD 0 /
DOTSLASH_JOIN 0 ./|x
DOTSLASH_JOIN_TWO 0 ./|x/y
LIST_IF_BODY 0 LIST-IF
LIST_LEADING_HASH 0 {{#x} {\nset ::hit HASH\n}}
LIST_LEADING_HASH_RUNS 1 {invalid command name "#x"}
LIST_LEADING_HASH_STRING_RUNS 0 {}
CONTAINER_LF 0 -1
ELEMENT_LF 0 1
ELEMENT_PIPE_LEAD 0 |
DICT_KEY_OVERWRITE 0 {|echo pwned}
FORMAT_C_PIPE 0 |
FORMAT_PRECISION 0 |x
CONCAT_TRIM 0 |x
STRING_MAP_LEAD 0 |xtmp
EXPR_TERNARY 0 {; rm}
REGEXP_EMBEDDED_N 0 1
REGEXP_ALTERNATION 0 1
REGEXP_CLASS_DASH 0 1
REGEXP_CLASS_ESCAPE_PIPE 0 1
REGEX_LITERAL_DASH 0 {-about {0 {}}}
NORMALIZE_DOT_SLASH 0 //evil.com
SUBST_RAN {} 1
SUBST_RAN -nocommands 1
SUBST_RAN -novariables 1
SUBST_RAN {-nocommands -novariables} 0
SUBST_RAN -backslashes 0
SUBST_RAN -commands 1
SUBST_RAN -variables 1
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
TILDE_NORMALIZE_LEAD 1 {can't normalize "~/x": No such file or directory}
TILDE_JOIN_LEAD 1 {can't normalize "~": No such file or directory}
DOTSLASH_JOIN 0 |x
DOTSLASH_JOIN_TWO 0 |x/y
LIST_IF_BODY 0 LIST-IF
LIST_LEADING_HASH 0 {{#x} {\nset ::hit HASH\n}}
LIST_LEADING_HASH_RUNS 1 {invalid command name "#x"}
LIST_LEADING_HASH_STRING_RUNS 0 {}
CONTAINER_LF 0 -1
ELEMENT_LF 0 1
ELEMENT_PIPE_LEAD 0 |
DICT_KEY_OVERWRITE 0 {|echo pwned}
FORMAT_C_PIPE 0 |
FORMAT_PRECISION 0 |x
CONCAT_TRIM 0 |x
STRING_MAP_LEAD 0 |xtmp
EXPR_TERNARY 0 {; rm}
REGEXP_EMBEDDED_N 1 {couldn't compile regular expression pattern: count follows nothing}
REGEXP_ALTERNATION 0 1
REGEXP_CLASS_DASH 0 1
REGEXP_CLASS_ESCAPE_PIPE 0 1
REGEX_LITERAL_DASH 1 {bad option "-about": must be -all, -expanded, -indices, -inline, -line, -lineanchor, -linestop, -nocase, -start, or --}
NORMALIZE_DOT_SLASH 1 {can't normalize "/./evil.com": No such file or directory}
SUBST_RAN {} 1
SUBST_RAN -nocommands 1
SUBST_RAN -novariables 1
SUBST_RAN {-nocommands -novariables} 0
SUBST_RAN -backslashes 0
SUBST_RAN -commands 0
SUBST_RAN -variables 0
```

- Standard error: empty
