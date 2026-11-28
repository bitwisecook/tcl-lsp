# iApp implementation: APL field and table variable shapes

## Question

plan Q22 and the APL variable request (`experiments/name-handling/apl-source-variable-geometry/f5-questions.md`, rows Simple and Nested table): what variable shape does an APL `string` field and a `table` produce in the implementation, and how is the `iapp` helper library included?

Filed under [apl-variable-geometry](../bigip/questions/apl-variable-geometry.md), [iapp-helper-library-and-apl-shapes](../bigip/questions/iapp-helper-library-and-apl-shapes.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the iApp implementation context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The presentation declares one string field and one two-column table; the service supplies `ROOT` and two rows, the second with a space in a cell. The values were supplied on the `tmsh create sys application service` command line (shown in the `CREATE` line), not through the browser form.

## Script

```tcl-visible
sys application template /Common/bnc_aq {
  actions { definition {
    implementation {
proc bq_emit {label value} { regsub -all {[\r\n]+} $value { / } value; set f [open /var/tmp/bnc_bq_c4f3d2d7.out a]; puts $f "BQ|iapp|$label|$value"; close $f }
set bq_obs {
    globals {lsort [info globals *__*]}
    simple-forms {list [catch {set ::basic__addr} a] $a [catch {set basic__addr} b] $b [catch {set {:::basic__addr}} c] $c}
    table-var {list [info exists ::ssl__members] [catch {set ::ssl__members} t] $t}
    table-type {list [array exists ::ssl__members] [llength $::ssl__members]}
    table-port {list [info exists ::ssl__members__port] [catch {set ::ssl__members__port} p] $p}
    iapp-pkg {list [catch {package present iapp} v] $v [llength [info commands ::iapp::*]]}
    macro_definition {string length $::macro_definition}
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
    presentation {
section basic {
  string addr
}
section ssl {
  table members {
    string port
    string host
  }
}

    }
  } }
}
```

## Results

### BIG-IP 21.1.0.1 build 0.0.26, iApp implementation

- Recorded version: BIG-IP 21.1.0.1 build 0.0.26
- Recorded input channel: `execute-action definition`, lines the implementation appended to a file under `/var/tmp`
- Exit status: Not recorded
- Standard output: Not recorded
- Standard error: Not recorded
- Recorded result:

```text-visible
LOAD rc=0
CREATE rc=0 $ tmsh -q create sys application service bnc_aq_svc template /Common/bnc_aq variables add { basic__addr { value ROOT } } tables add { ssl__members { column-names { port host } rows { { row { 443 h1 } } { row { 8443 "h 2" } } } } }
LOG(create) BQ|iapp|globals|0|basic__addr ssl__members
LOG(create) BQ|iapp|simple-forms|0|0 ROOT 0 ROOT 0 ROOT
LOG(create) BQ|iapp|table-var|0|1 0 {{{ /     host h1 /     port 443 / }} {{ /     host h 2 /     port 8443 / }}}
LOG(create) BQ|iapp|table-type|0|0 2
LOG(create) BQ|iapp|table-port|0|0 1 {can't read "::ssl__members__port": no such variable}
LOG(create) BQ|iapp|iapp-pkg|0|0 1.5.3 19
LOG(create) BQ|iapp|macro_definition|0|0
LOG(create) BQ|iapp|done|1
RUN rc=0
LOG BQ|iapp|globals|0|basic__addr ssl__members
LOG BQ|iapp|simple-forms|0|0 ROOT 0 ROOT 0 ROOT
LOG BQ|iapp|table-var|0|1 0 {{{ /     host h1 /     port 443 / }} {{ /     host h 2 /     port 8443 / }}}
LOG BQ|iapp|table-type|0|0 2
LOG BQ|iapp|table-port|0|0 1 {can't read "::ssl__members__port": no such variable}
LOG BQ|iapp|iapp-pkg|0|0 1.5.3 19
LOG BQ|iapp|macro_definition|0|0
LOG BQ|iapp|done|1
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
