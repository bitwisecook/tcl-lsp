# Four-context parse parity: `cli script`

## Question

plan Q11 (parse-parity half): do the 34 grammar, newline, expression and numeral cases of `scripts/dev/bigip-probes/suites/10-context-parity.cases` parse and evaluate the same in TMM, a `cli script`, an iApp implementation, iCall and on-box tclsh? The 2026-08-26 run of this case list is only a raw transcript (`results/10-context-parity.txt`); this is the recorded rerun on 21.1. Each case is evaluated under `catch` from a variable, so a parse error is an observation.

Filed under [scriptd-interpreter-identity](../bigip/questions/scriptd-interpreter-identity.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the tmsh `cli script` context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The probe body is identical in every context of this set; only the wrapper and the emitter differ. Each labelled script runs under `catch` with `eval`.

## Script

```tcl-visible
cli script /Common/bnc_cq {
proc bq_emit {label value} { regsub -all {[\r\n]+} $value { / } value; puts "BQ|cli|$label|$value" }
proc script::run {} {
set bq_obs {
    g_if_control {if {1} {set ::m 42}; set ::m}
    g_if_chain {if {1}{set ::m 43}; set ::m}
    g_list_chain {list {a}{b}}
    g_set_chain {set zq {a}{b}}
    g_cmd_glued {if{1}{set ::m 44}}
    g_expansion {list {*}{a b}}
    g_expansion_var {set zl {a b c}; list {*}$zl}
    g_expansion_var_len {set zl {a b c}; llength [list {*}$zl]}
    g_expansion_nested {set za {a b}; set zb c; set zm [list {*}$za {*}$zb]; list [llength $zm] $zm}
    g_expansion_braced_value {set zl {x {y z}}; set zm [list {*}$zl]; list [llength $zm] $zm}
    g_expansion_cmd_word {set zm [list {*}[list a b]]; list [llength $zm] $zm}
    g_quote_chain {list "a"b}
    g_dollarbrace {set zz XX; list ${zz}b}
    n_if_nextline {if {1}
{set ::m 45}
set ::m}
    n_while_nextline {set n 1
while {$n < 30}
{
set n 31
}
set n}
    n_else_nextline {set o no
if {0} {set o then}
else {set o else}
set o}
    n_list_absorb {list a b
{c}}
    n_blank_breaks {if {1}

{set ::m 46}}
    n_comment_breaks {if {1}
# c
{set ::m 47}}
    e_starts_with {expr {"abc" starts_with "a"}}
    e_contains {expr {"abc" contains "b"}}
    e_matches {expr {"abc" matches "abc"}}
    e_and_word {expr {1 and 1}}
    e_adjacent_eq {expr {"a"eq"a"}}
    num_octal {expr {010}}
    num_hex {expr {0x10}}
    num_binary {expr {0b101}}
    num_exp {expr {1e3}}
    s_dict {dict set d a 1}
    s_lassign {lassign {1 2} p q}
    s_lmap {lmap i {1 2} {set i}}
    s_try {try {set x 1}}
    s_throw {throw {A B} msg}
    s_apply {apply {{} {return 1}}}
    s_package {package names}
    s_interp {interp aliases}
    s_namespace {namespace current}
    s_exec {exec /bin/true}
    s_after {after 1}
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
OUT BQ|cli|g_if_control|0|42
OUT BQ|cli|g_if_chain|0|43
OUT BQ|cli|g_list_chain|0|a b
OUT BQ|cli|g_set_chain|1|wrong # args: should be "set varName ?newValue?"
OUT BQ|cli|g_cmd_glued|1|invalid command name "if{1}{set"
OUT BQ|cli|g_expansion|0|* {a b}
OUT BQ|cli|g_expansion_var|0|* {a b c}
OUT BQ|cli|g_expansion_var_len|0|2
OUT BQ|cli|g_expansion_nested|0|4 {* {a b} * c}
OUT BQ|cli|g_expansion_braced_value|0|2 {* {x {y z}}}
OUT BQ|cli|g_expansion_cmd_word|0|2 {* {a b}}
OUT BQ|cli|g_quote_chain|0|a b
OUT BQ|cli|g_dollarbrace|0|XXb
OUT BQ|cli|n_if_nextline|0|45
OUT BQ|cli|n_while_nextline|0|31
OUT BQ|cli|n_else_nextline|0|else
OUT BQ|cli|n_list_absorb|0|a b c
OUT BQ|cli|n_blank_breaks|1|wrong # args: no script following "{1}" argument
OUT BQ|cli|n_comment_breaks|1|wrong # args: no script following "{1}" argument
OUT BQ|cli|e_starts_with|0|1
OUT BQ|cli|e_contains|0|1
OUT BQ|cli|e_matches|0|1
OUT BQ|cli|e_and_word|0|1
OUT BQ|cli|e_adjacent_eq|0|1
OUT BQ|cli|num_octal|0|8
OUT BQ|cli|num_hex|0|16
OUT BQ|cli|num_binary|1|syntax error in expression "0b101": extra tokens at end of expression
OUT BQ|cli|num_exp|0|1000.0
OUT BQ|cli|s_dict|1|invalid command name "dict"
OUT BQ|cli|s_lassign|1|invalid command name "lassign"
OUT BQ|cli|s_lmap|1|invalid command name "lmap"
OUT BQ|cli|s_try|1|invalid command name "try"
OUT BQ|cli|s_throw|1|invalid command name "throw"
OUT BQ|cli|s_apply|1|invalid command name "apply"
OUT BQ|cli|s_package|0|Tcl
OUT BQ|cli|s_interp|0|
OUT BQ|cli|s_namespace|0|::script
OUT BQ|cli|s_exec|0|
OUT BQ|cli|s_after|0|
OUT BQ|cli|done|1
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
