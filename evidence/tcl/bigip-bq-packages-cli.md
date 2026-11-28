# Bundled packages: `cli script`

## Question

plan Q12 (and Q22's package half): which versions of `http`, `uri`, `uuencode`, `sha256` and the other packages that `package names` lists ship with this release, and are they F5's copies or tcllib's? For each name: `package require`, `package present`, the `package ifneeded` script, and `info loaded`.

Filed under [scriptd-bundled-packages](../bigip/questions/scriptd-bundled-packages.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the tmsh `cli script` context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The probe body is identical in every context of this set; only the wrapper and the emitter differ. Each labelled script runs under `catch` with `eval`.

## Script

```tcl-visible
cli script /Common/bnc_cq {
proc bq_emit {label value} { regsub -all {[\r\n]+} $value { / } value; puts "BQ|cli|$label|$value" }
proc script::run {} {
set bq_obs {
    names {lsort [package names]}
    each {set out {}; foreach p [lsort [package names]] { set c [catch {package require $p} v]; set pr [catch {package present $p} pv]; lappend out [list $p $c $v $pv] }; set out}
    ifneeded {set out {}; foreach p [lsort [package names]] { foreach v [package versions $p] { lappend out [list $p $v [string range [package ifneeded $p $v] 0 160]] } }; set out}
    loaded-after {info loaded}
    auto_path {set ::auto_path}
    tcllib-markers {set out {}; foreach p {uri http sha256 uuencode base64 md5 json} { if {![catch {package present $p} v]} { lappend out [list $p $v [info exists ::${p}::version] [llength [info commands ::${p}::*]]] } }; set out}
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
OUT BQ|cli|names|0|Tcl
OUT BQ|cli|each|0|{Tcl 0 8.4 8.4}
OUT BQ|cli|ifneeded|0|
OUT BQ|cli|loaded-after|0|
OUT BQ|cli|auto_path|0|/usr/share/compat-tcl8.4/ /usr/share ./lib /usr/lib
OUT BQ|cli|tcllib-markers|0|
OUT BQ|cli|done|1
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
