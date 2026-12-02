# Guarded variable reads and hexadecimal conversion

## Question

Do the two guard patterns reduced from [issue #2290](https://github.com/bitwisecook/tcl-lsp/issues/2290) ensure that `data` and `type` exist at the reads, and do the two changes expose the corresponding undefined reads? The script also checks the `%x` conversion recommended for [issue #2507](https://github.com/bitwisecook/tcl-lsp/issues/2507). These are interpreter observations.

## Assumptions

Each interpreter ran the script as a file on native arm64 macOS on 2 December 2026 with `LC_ALL=C`, `TCL_LIBRARY` unset and no script arguments. Other inherited environment values were not recorded. The working directory was the repository root. The script loads [the reduced Tcl fixture](../../rust/tcl-compiler/tests/data/lsp-external-bindings/2290-guards.tcl), which uses core commands and excludes external packages from the report.

## Script

```tcl-visible
set fixture [open rust/tcl-compiler/tests/data/lsp-external-bindings/2290-guards.tcl r]
set program [read $fixture]
close $fixture
eval $program
foreach {call expected} {{measure 1 0 0 sample} {sample min} {measure 0 1 0} {{} max} {measure 0 0 0 sample} sample {measure 0 0 0} {}} {
    set actual [eval $call]
    if {![string equal $expected $actual]} {error "unexpected guard result for $call: $actual"}
}
foreach {from replace call variable} {
    {|| [info exists max]} {|| [info exists other]} {measure 0 0 1 sample} type
    {set mode {}} {unset -nocomplain data} {measure 0 0 0 sample} data
} {
    eval [string map [list $from $replace] $program]
    if {![catch $call message]} {error "expected an undefined read of $variable"}
    if {![string match *\"$variable\"* $message]} {error "unexpected guard error: $message"}
}
set converted 0
if {[scan ff %x converted] != 1 || $converted != 255} {error "hex scan failed"}
puts "[info patchlevel] guard positives=4 guard undefined reads=2 hex=255"
```

## Results

### Tcl 8.4.20

- Launch argv: `tclsh8.4 tcl-work-guard-fixture-oracle.tcl`
- Exit status: 0
- Standard error: empty
- Standard output:

```text-visible
8.4.20 guard positives=4 guard undefined reads=2 hex=255
```

### Tcl 8.5.19

- Launch argv: `tclsh8.5 tcl-work-guard-fixture-oracle.tcl`
- Exit status: 0
- Standard error: empty
- Standard output:

```text-visible
8.5.19 guard positives=4 guard undefined reads=2 hex=255
```

### Tcl 8.6.18

- Launch argv: `tclsh8.6 tcl-work-guard-fixture-oracle.tcl`
- Exit status: 0
- Standard error: empty
- Standard output:

```text-visible
8.6.18 guard positives=4 guard undefined reads=2 hex=255
```

### Tcl 9.0.4

- Launch argv: `tclsh9.0 tcl-work-guard-fixture-oracle.tcl`
- Exit status: 0
- Standard error: empty
- Standard output:

```text-visible
9.0.4 guard positives=4 guard undefined reads=2 hex=255
```

### Tcl 9.1.0

- Launch argv: `tclsh9.1 tcl-work-guard-fixture-oracle.tcl`
- Exit status: 0
- Standard error: empty
- Standard output:

```text-visible
9.1.0 guard positives=4 guard undefined reads=2 hex=255
```
