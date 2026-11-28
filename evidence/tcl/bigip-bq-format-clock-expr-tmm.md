# `format`, `clock` and constant `expr` forms: TMM `RULE_INIT`

## Question

plan Q27 (`format %c` of negative values), Q28 (character model under `scriptd`), Q29 (`format %#x 0`, `%#o 8`), Q30 (`clock add`, `%Ez`, `clock scan -format`), and bigip-name-checks section 6 items 10 (`1 << 70`), 11 (string character model), 13 (octal constants), 14 (double overflow) and 15 (word comparison operators outside iRules). The constant folder and the `Family::F5Tcl` character model need the answer for each host.

Filed under [expr-wide-shift](../bigip/questions/expr-wide-shift.md), [format-c-negative](../bigip/questions/format-c-negative.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the TMM `RULE_INIT` context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The probe body is identical in every context of this set; only the wrapper and the emitter differ. Each labelled script runs under `catch` with `eval`.

## Script

```tcl-visible
ltm rule /Common/bnc_rq {
when RULE_INIT {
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
    if {[string length $bq_r] <= 700} { log local0. "BQ|tmm[TMM::cmp_unit]|$bq_l| $bq_c|$bq_r"; continue }
    for {set bq_i 0} {$bq_i * 700 < [string length $bq_r]} {incr bq_i} {
        log local0. "BQ|tmm[TMM::cmp_unit]|$bq_l#$bq_i|$bq_c|[string range $bq_r [expr {$bq_i * 700}] [expr {$bq_i * 700 + 699}]]"
    }
}
log local0. "BQ|tmm[TMM::cmp_unit]|done|1"
}
}
```

## Results

### BIG-IP 21.1.0.1 build 0.0.26, TMM `RULE_INIT`

- Recorded version: BIG-IP 21.1.0.1 build 0.0.26
- Recorded input channel: rule load, `log local0.` lines in `/var/log/ltm`
- Exit status: Not recorded
- Standard output: Not recorded
- Standard error: Not recorded
- Recorded result:

```text-visible
LOAD rc=0
LOG BQ|tmm0|alt-o0| 0|0
LOG BQ|tmm0|alt-o8| 0|010
LOG BQ|tmm0|alt-x0| 0|0
LOG BQ|tmm0|alt-x255| 0|0xff
LOG BQ|tmm0|char-bmp| 1|invalid command name "encoding"
LOG BQ|tmm0|char-model| 1|invalid command name "encoding"
LOG BQ|tmm0|clock-Ez| 0|+0000
LOG BQ|tmm0|clock-add| 1|bad option "add": must be clicks, format, scan, or seconds
LOG BQ|tmm0|clock-ms| 1|bad option "milliseconds": must be clicks, format, scan, or seconds
LOG BQ|tmm0|clock-scan-format| 1|bad switch "-format": must be -base or -gmt
LOG BQ|tmm0|dict| 1|invalid command name "dict"
LOG BQ|tmm0|done|1
LOG BQ|tmm0|format-c| 0|65 1 41 -1 2 ffbf -127 2 fe81 -383 2 fa81 255 1 ff 256 1 00 65535 1 ff 65536 1 fd
LOG BQ|tmm0|lassign| 1|invalid command name "lassign"
LOG BQ|tmm0|octal| 0|3 9 -8
LOG BQ|tmm0|overflow| 1|floating-point value too large to represent
LOG BQ|tmm0|shift63| 0|-9223372036854775808 1 2147483648 4294967296
LOG BQ|tmm0|shift70| 0|64 0 -64
LOG BQ|tmm0|wide| 0|1099511627776 2147483648 2147483648
LOG BQ|tmm0|word-bool| 0|1 1 1
LOG BQ|tmm0|word-ops| 0|1 1 1 1
LOG BQ|tmm1|alt-o0| 0|0
LOG BQ|tmm1|alt-o8| 0|010
LOG BQ|tmm1|alt-x0| 0|0
LOG BQ|tmm1|alt-x255| 0|0xff
LOG BQ|tmm1|char-bmp| 1|invalid command name "encoding"
LOG BQ|tmm1|char-model| 1|invalid command name "encoding"
LOG BQ|tmm1|clock-Ez| 0|+0000
LOG BQ|tmm1|clock-add| 1|bad option "add": must be clicks, format, scan, or seconds
LOG BQ|tmm1|clock-ms| 1|bad option "milliseconds": must be clicks, format, scan, or seconds
LOG BQ|tmm1|clock-scan-format| 1|bad switch "-format": must be -base or -gmt
LOG BQ|tmm1|dict| 1|invalid command name "dict"
LOG BQ|tmm1|done|1
LOG BQ|tmm1|format-c| 0|65 1 41 -1 2 ffbf -127 2 fe81 -383 2 fa81 255 1 ff 256 1 00 65535 1 ff 65536 1 fd
LOG BQ|tmm1|lassign| 1|invalid command name "lassign"
LOG BQ|tmm1|octal| 0|3 9 -8
LOG BQ|tmm1|overflow| 1|floating-point value too large to represent
LOG BQ|tmm1|shift63| 0|-9223372036854775808 1 2147483648 4294967296
LOG BQ|tmm1|shift70| 0|64 0 -64
LOG BQ|tmm1|wide| 0|1099511627776 2147483648 2147483648
LOG BQ|tmm1|word-bool| 0|1 1 1
LOG BQ|tmm1|word-ops| 0|1 1 1 1
LOG BQ|tmm2|alt-o0| 0|0
LOG BQ|tmm2|alt-o8| 0|010
LOG BQ|tmm2|alt-x0| 0|0
LOG BQ|tmm2|alt-x255| 0|0xff
LOG BQ|tmm2|char-bmp| 1|invalid command name "encoding"
LOG BQ|tmm2|char-model| 1|invalid command name "encoding"
LOG BQ|tmm2|clock-Ez| 0|+0000
LOG BQ|tmm2|clock-add| 1|bad option "add": must be clicks, format, scan, or seconds
LOG BQ|tmm2|clock-ms| 1|bad option "milliseconds": must be clicks, format, scan, or seconds
LOG BQ|tmm2|clock-scan-format| 1|bad switch "-format": must be -base or -gmt
LOG BQ|tmm2|dict| 1|invalid command name "dict"
LOG BQ|tmm2|done|1
LOG BQ|tmm2|format-c| 0|65 1 41 -1 2 ffbf -127 2 fe81 -383 2 fa81 255 1 ff 256 1 00 65535 1 ff 65536 1 fd
LOG BQ|tmm2|lassign| 1|invalid command name "lassign"
LOG BQ|tmm2|octal| 0|3 9 -8
LOG BQ|tmm2|overflow| 1|floating-point value too large to represent
LOG BQ|tmm2|shift63| 0|-9223372036854775808 1 2147483648 4294967296
LOG BQ|tmm2|shift70| 0|64 0 -64
LOG BQ|tmm2|wide| 0|1099511627776 2147483648 2147483648
LOG BQ|tmm2|word-bool| 0|1 1 1
LOG BQ|tmm2|word-ops| 0|1 1 1 1
LOG BQ|tmm3|alt-o0| 0|0
LOG BQ|tmm3|alt-o8| 0|010
LOG BQ|tmm3|alt-x0| 0|0
LOG BQ|tmm3|alt-x255| 0|0xff
LOG BQ|tmm3|char-bmp| 1|invalid command name "encoding"
LOG BQ|tmm3|char-model| 1|invalid command name "encoding"
LOG BQ|tmm3|clock-Ez| 0|+0000
LOG BQ|tmm3|clock-add| 1|bad option "add": must be clicks, format, scan, or seconds
LOG BQ|tmm3|clock-ms| 1|bad option "milliseconds": must be clicks, format, scan, or seconds
LOG BQ|tmm3|clock-scan-format| 1|bad switch "-format": must be -base or -gmt
LOG BQ|tmm3|dict| 1|invalid command name "dict"
LOG BQ|tmm3|done|1
LOG BQ|tmm3|format-c| 0|65 1 41 -1 2 ffbf -127 2 fe81 -383 2 fa81 255 1 ff 256 1 00 65535 1 ff 65536 1 fd
LOG BQ|tmm3|lassign| 1|invalid command name "lassign"
LOG BQ|tmm3|octal| 0|3 9 -8
LOG BQ|tmm3|overflow| 1|floating-point value too large to represent
LOG BQ|tmm3|shift63| 0|-9223372036854775808 1 2147483648 4294967296
LOG BQ|tmm3|shift70| 0|64 0 -64
LOG BQ|tmm3|wide| 0|1099511627776 2147483648 2147483648
LOG BQ|tmm3|word-bool| 0|1 1 1
LOG BQ|tmm3|word-ops| 0|1 1 1 1
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
