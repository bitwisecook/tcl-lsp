# Leading `|` in path-command results and `open` pipeline selection

## Question

Can the result of `file normalize` begin with `|`, and is it ever empty? Does `file join` keep a leading `|` from an empty or relative first argument, and does a later absolute argument replace the earlier ones? Can `file tail` and `file dirname` return a `|`-led value from an input that does not begin with `|`? Does `list` quoting stop `open` from selecting a command pipeline? These rows back the taint design's value-shape facts for `open`'s pipeline hazard (W103, T100) and its path sink (W313) in [393](../../docs/design/registry/model/393-taint.md#value-shape-advisory-twins-and-trust): a colour claimed for a command's result must hold for every successful result. The file does not measure the analyser, the compiler or the VM.

## Assumptions

Each row used a fresh process on 2026-12-01 UTC with the exact script below on standard input, no command-line arguments, `LC_ALL=C` and the working directory `/tmp/claude-0/w103`; `NORMALIZE_PIPE_LEAD` and `NORMALIZE_DASH_LEAD` print only the first character so that the working directory does not enter the result. `/tmp` and `/etc` existed; `/safe` did not. `OPEN_LIST_NOSPACE` ran `echo` through `/bin/sh` and records the length of what it read: 1 is the newline `echo` printed. The Tcl rows are the session's reference `tclsh` builds; the Jim row is the pinned oracle built by `scripts/dev/ensure-jim-oracle.sh` at the revision in `rust/tcl-test-support/jim-reference.txt`. Other inherited environment details: Not recorded. Only Linux was run: Windows path forms (drive letters, UNC shares) are not covered, and BIG-IP was not run.

## Script

```tcl-visible
proc row {name script} {
    set code [catch {uplevel #0 $script} result]
    puts [list $name $code $result]
}
puts [list VERSION [info patchlevel]]
row NORMALIZE_EMPTY {file normalize ""}
row NORMALIZE_PIPE_LEAD {string index [file normalize "|echo x"] 0}
row NORMALIZE_DASH_LEAD {string index [file normalize "-force"] 0}
row NORMALIZE_DOTDOT {file normalize "/tmp/../etc/passwd"}
row JOIN_EMPTY_FIRST {file join "" "|x"}
row JOIN_PIPE_FIRST {file join "|x" y}
row JOIN_ABSOLUTE_LATER {file join /safe /etc/passwd}
row JOIN_DOTDOT {file join /safe ../etc}
row TAIL_PIPE {file tail "|cmd"}
row TAIL_INNER_PIPE {file tail "/safe/|cmd"}
row DIRNAME_PIPE {file dirname "|a/b"}
row PATHTYPE_PIPE {file pathtype "|x"}
row LIST_NOSPACE {list "|true"}
row LIST_SPACE {list "|echo x"}
row OPEN_LIST_NOSPACE {set f [open [list "|echo"] r]; set n [string length [read $f]]; close $f; set n}
row OPEN_LIST_SPACE {open [list "|echo x"] r}
row OPEN_EMPTY {open "" r}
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
NORMALIZE_EMPTY 0 {}
NORMALIZE_PIPE_LEAD 0 /
NORMALIZE_DASH_LEAD 0 /
NORMALIZE_DOTDOT 0 /etc/passwd
JOIN_EMPTY_FIRST 0 |x
JOIN_PIPE_FIRST 0 |x/y
JOIN_ABSOLUTE_LATER 0 /etc/passwd
JOIN_DOTDOT 0 /safe/../etc
TAIL_PIPE 0 |cmd
TAIL_INNER_PIPE 0 |cmd
DIRNAME_PIPE 0 |a
PATHTYPE_PIPE 0 relative
LIST_NOSPACE 0 |true
LIST_SPACE 0 {{|echo x}}
OPEN_LIST_NOSPACE 0 1
OPEN_LIST_SPACE 1 {couldn't open "{|echo x}": no such file or directory}
OPEN_EMPTY 1 {couldn't open "": no such file or directory}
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
NORMALIZE_EMPTY 0 {}
NORMALIZE_PIPE_LEAD 0 /
NORMALIZE_DASH_LEAD 0 /
NORMALIZE_DOTDOT 0 /etc/passwd
JOIN_EMPTY_FIRST 0 |x
JOIN_PIPE_FIRST 0 |x/y
JOIN_ABSOLUTE_LATER 0 /etc/passwd
JOIN_DOTDOT 0 /safe/../etc
TAIL_PIPE 0 |cmd
TAIL_INNER_PIPE 0 |cmd
DIRNAME_PIPE 0 |a
PATHTYPE_PIPE 0 relative
LIST_NOSPACE 0 |true
LIST_SPACE 0 {{|echo x}}
OPEN_LIST_NOSPACE 0 1
OPEN_LIST_SPACE 1 {couldn't open "{|echo x}": no such file or directory}
OPEN_EMPTY 1 {couldn't open "": no such file or directory}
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
NORMALIZE_EMPTY 0 {}
NORMALIZE_PIPE_LEAD 0 /
NORMALIZE_DASH_LEAD 0 /
NORMALIZE_DOTDOT 0 /etc/passwd
JOIN_EMPTY_FIRST 0 |x
JOIN_PIPE_FIRST 0 |x/y
JOIN_ABSOLUTE_LATER 0 /etc/passwd
JOIN_DOTDOT 0 /safe/../etc
TAIL_PIPE 0 |cmd
TAIL_INNER_PIPE 0 |cmd
DIRNAME_PIPE 0 |a
PATHTYPE_PIPE 0 relative
LIST_NOSPACE 0 |true
LIST_SPACE 0 {{|echo x}}
OPEN_LIST_NOSPACE 0 1
OPEN_LIST_SPACE 1 {couldn't open "{|echo x}": no such file or directory}
OPEN_EMPTY 1 {couldn't open "": no such file or directory}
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
NORMALIZE_EMPTY 0 {}
NORMALIZE_PIPE_LEAD 0 /
NORMALIZE_DASH_LEAD 0 /
NORMALIZE_DOTDOT 0 /etc/passwd
JOIN_EMPTY_FIRST 0 |x
JOIN_PIPE_FIRST 0 |x/y
JOIN_ABSOLUTE_LATER 0 /etc/passwd
JOIN_DOTDOT 0 /safe/../etc
TAIL_PIPE 0 |cmd
TAIL_INNER_PIPE 0 |cmd
DIRNAME_PIPE 0 |a
PATHTYPE_PIPE 0 relative
LIST_NOSPACE 0 |true
LIST_SPACE 0 {{|echo x}}
OPEN_LIST_NOSPACE 0 1
OPEN_LIST_SPACE 1 {couldn't open "{|echo x}": no such file or directory}
OPEN_EMPTY 1 {couldn't open "": no such file or directory}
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
NORMALIZE_EMPTY 0 {}
NORMALIZE_PIPE_LEAD 0 /
NORMALIZE_DASH_LEAD 0 /
NORMALIZE_DOTDOT 0 /etc/passwd
JOIN_EMPTY_FIRST 0 |x
JOIN_PIPE_FIRST 0 |x/y
JOIN_ABSOLUTE_LATER 0 /etc/passwd
JOIN_DOTDOT 0 /safe/../etc
TAIL_PIPE 0 |cmd
TAIL_INNER_PIPE 0 |cmd
DIRNAME_PIPE 0 |a
PATHTYPE_PIPE 0 relative
LIST_NOSPACE 0 |true
LIST_SPACE 0 {{|echo x}}
OPEN_LIST_NOSPACE 0 1
OPEN_LIST_SPACE 1 {couldn't open "{|echo x}": no such file or directory}
OPEN_EMPTY 1 {couldn't open "": no such file or directory}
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
NORMALIZE_EMPTY 1 {can't normalize "": No such file or directory}
NORMALIZE_PIPE_LEAD 1 {can't normalize "|echo x": No such file or directory}
NORMALIZE_DASH_LEAD 1 {can't normalize "-force": No such file or directory}
NORMALIZE_DOTDOT 0 /etc/passwd
JOIN_EMPTY_FIRST 0 |x
JOIN_PIPE_FIRST 0 |x/y
JOIN_ABSOLUTE_LATER 0 /etc/passwd
JOIN_DOTDOT 0 /safe/../etc
TAIL_PIPE 0 |cmd
TAIL_INNER_PIPE 0 |cmd
DIRNAME_PIPE 0 |a
PATHTYPE_PIPE 1 {file, unknown command "pathtype": should be atime, copy, delete, dirname, executable, exists, extension, isdirectory, isfile, join, link, lstat, mkdir, mtime, mtimeus, normalize, owned, readable, readlink, rename, rootname, size, split, stat, tail, tempfile, type, writable}
LIST_NOSPACE 0 |true
LIST_SPACE 0 {{|echo x}}
OPEN_LIST_NOSPACE 0 1
OPEN_LIST_SPACE 1 {{|echo x}: No such file or directory}
OPEN_EMPTY 1 {: No such file or directory}
```

- Standard error: empty
