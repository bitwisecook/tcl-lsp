# Incoming source in a command substitution

Use the exact absolute filenames when substituting these three fixture names.
The driver installs an execution trace to expose the first assignment in
the otherwise ordinary entry.

```tcl
# lib.tcl
proc peek {} {upvar 1 s v; puts $v}
```

```tcl
# main.tcl
source {/absolute/lib.tcl}
proc p {} {set s 1; set s 2; peek}
p
```

```tcl
# driver.tcl
proc observe {command op} {
    if {[lindex $command 1] eq "s"} {puts [lindex $command 2]}
}
trace add execution set enter observe
list [source {/absolute/main.tcl}]
```

With all three files admitted to the same workspace, the preserved
`326248d21` server sends W220 for the first store in `main.tcl`
([fresh result](candidate-before.json)). Tcl 8.4.20, 8.5.19, 8.6.18,
9.0.5 and 9.1.0 execute the driver with normal completion, empty stderr,
and the three lines `1`, `2`, `2`. The nested source enters the same
interpreter and the trace observes both writes.

[Exact #3217 review finding](https://github.com/bitwisecook/tcl-lsp/pull/3217#discussion_r4993264653).
Chunk 03 owns the single-PR source-target traversal correction.

## Incoming alias control

Replace the last command in the driver with these two lines:

```tcl
interp alias {} enter {} source
enter {/absolute/main.tcl}
```

All five pinned interpreters still print `1`, `2`, `2` with empty
stderr and exit 0. The same fresh `326248d21` server still emits W220
([result](alias-candidate-before.json)). This exercises the same
inherited interpreter state without a literal `source` head in the
driver's call to the entry. The board tracks it as Q01.23.

## Deferred procedure and evaluated script controls

Each variant runs in a separate workspace with the same library and main file.
For the deferred procedure, end the driver with:

```tcl
proc run {} {source {/absolute/main.tcl}}
run
```

For the evaluated script, use:

```tcl
set script {source {/absolute/main.tcl}}
eval $script
```

All five pinned Tcl versions produce the same three lines for both variants.
Settled LSP diagnostics on the fresh `326248d21` server with dialect Tcl 8.6
show W220 at 1:15 for the [deferred procedure](procedure-candidate-before.json)
and [evaluated script](eval-candidate-before.json). The
[direct-source control](direct-candidate-before.json) already suppresses the
diagnostic. See the [portable workspace replay](../../workspace-replay.py)
and its [45 pinned native rows](native.tsv).
