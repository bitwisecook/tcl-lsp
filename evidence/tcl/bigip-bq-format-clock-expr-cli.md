# `format`, `clock` and constant `expr` forms: `cli script`

## Question

plan Q27 (`format %c` of negative values), Q28 (character model under `scriptd`), Q29 (`format %#x 0`, `%#o 8`), Q30 (`clock add`, `%Ez`, `clock scan -format`), and bigip-name-checks section 6 items 10 (`1 << 70`), 11 (string character model), 13 (octal constants), 14 (double overflow) and 15 (word comparison operators outside iRules). The constant folder and the `Family::F5Tcl` character model need the answer for each host.

Filed under [expr-double-overflow](../bigip/questions/expr-double-overflow.md), [expr-wide-shift](../bigip/questions/expr-wide-shift.md), [expr-word-operators](../bigip/questions/expr-word-operators.md), [format-c-negative](../bigip/questions/format-c-negative.md), [string-character-model](../bigip/questions/string-character-model.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the tmsh `cli script` context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The probe body is identical in every context of this set; only the wrapper and the emitter differ. Each labelled script runs under `catch` with `eval`.

## Script

```tcl-visible
cli script /Common/bnc_cq {
proc bq_emit {label value} { regsub -all {[\r\n]+} $value { / } value; puts "BQ|cli|$label|$value" }
proc script::run {} {
set bq_obs {
    format-c {set out {}; foreach v {65 -1 -127 -383 255 256 65535 65536} { set r [format %c $v]; binary scan $r H* h; lappend out $v [string length $r] $h }; set out}
    alt-x0 {format %#x 0}
    alt-o8 {format %#o 8}
    alt-o0 {format %#o 0}
    alt-x255 {format %#x 255}
    clock-add {clock add 0 1 day}
    clock-Ez {clock format 0 -format %Ez -gmt 1}
    clock-scan-format {clock scan {2026-01-02} -format {%Y-%m-%d} -gmt 1}
    clock-ms {string is integer [clock milliseconds]}
    char-model {set s [encoding convertfrom utf-8 "\xF0\x9F\x98\x80"]; list [string length $s] [scan [string index $s 0] %c]}
    char-bmp {set s [encoding convertfrom utf-8 "\xE4\xB8\xAD"]; list [string length $s] [scan [string index $s 0] %c] [string bytelength $s]}
    shift70 {list [expr {1 << 70}] [expr {(1 << 70) == 0}] [expr {-(1 << 70)}]}
    shift63 {list [expr {1 << 63}] [expr {1 << 64}] [expr {1 << 31}] [expr {1 << 32}]}
    octal {list [expr {1 + 2}] [expr {010 + 1}] [expr {-010}]}
    overflow {expr {1e308 * 10}}
    word-ops {list [expr {"abcde" contains "cd"}] [expr {"abcde" starts_with "ab"}] [expr {"abcde" ends_with "de"}] [expr {"abc" equals "abc"}]}
    word-bool {list [expr {1 and 1}] [expr {not 0}] [expr {1 or 0}]}
    lassign {list [lassign {a b c} x y] $x $y}
    dict {dict create a 1}
    wide {list [expr {wide(1) << 40}] [expr {2147483647 + 1}] [expr {int(2147483648.0)}]}
}
foreach {bq_l bq_s} $bq_obs {
    set bq_c [catch {eval $bq_s} bq_r]
    if {[string length $bq_r] <= 700} { bq_emit $bq_l "$bq_c|$bq_r"; continue }
    for {set bq_i 0} {$bq_i * 700 < [string length $bq_r]} {incr bq_i} {
        bq_emit "$bq_l#$bq_i" "$bq_c|[string range $bq_r [expr {$bq_i * 700}] [expr {$bq_i * 700 + 699}]]"
    }
}
bq_emit done 1
}
}
```

## Results

### BIG-IP 21.1.0.1 build 0.0.26, tmsh `cli script`

- Recorded version: BIG-IP 21.1.0.1 build 0.0.26
- Recorded input channel: `tmsh run cli script`, standard output
- Exit status: decoded below
- Standard output: decoded below
- Standard error: Not recorded
- Recorded result:

```text-visible
LOAD rc=0
RUN rc=0
OUT BQ|cli|format-c|0|65 1 41 -1 2 ffbf -127 2 fe81 -383 2 fa81 255 1 ff 256 1 00 65535 1 ff 65536 1 fd
OUT BQ|cli|alt-x0|0|0
OUT BQ|cli|alt-o8|0|010
OUT BQ|cli|alt-o0|0|0
OUT BQ|cli|alt-x255|0|0xff
OUT BQ|cli|clock-add|1|bad option "add": must be clicks, format, scan, or seconds
OUT BQ|cli|clock-Ez|0|+0000
OUT BQ|cli|clock-scan-format|1|bad switch "-format": must be -base or -gmt
OUT BQ|cli|clock-ms|1|bad option "milliseconds": must be clicks, format, scan, or seconds
OUT BQ|cli|char-model|0|4 240
OUT BQ|cli|char-bmp|0|1 20013 3
OUT BQ|cli|shift70|0|64 0 -64
OUT BQ|cli|shift63|0|-2147483648 1 -2147483648 1
OUT BQ|cli|octal|0|3 9 -8
OUT BQ|cli|overflow|1|floating-point value too large to represent
OUT BQ|cli|word-ops|0|1 1 1 1
OUT BQ|cli|word-bool|0|1 1 1
OUT BQ|cli|lassign|1|invalid command name "lassign"
OUT BQ|cli|dict|1|invalid command name "dict"
OUT BQ|cli|wide|1|integer value too large to represent
OUT BQ|cli|done|1
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
