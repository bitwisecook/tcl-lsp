# Interpreter identity: `cli script`

## Question

plan Q11: is the interpreter that runs tmsh `cli script` objects the `scriptd` build of f5-tcl (the iApp and iCall interpreter), or a third build? Item 301 models it. Known differences on record are in `tcl_platform` and `info vartype`. Each context runs the same probe body: patch level, `tcl_platform`, whether `info vartype` exists, the command count and list, the current namespace and level, `info library`, `info loaded` and the executable.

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
    patchlevel {info patchlevel}
    tclversion {info tclversion}
    tcl_patchLevel {list [info exists ::tcl_patchLevel] [expr {[info exists ::tcl_patchLevel] ? $::tcl_patchLevel : {}}]}
    platform {array get ::tcl_platform}
    vartype {info vartype ::tcl_platform}
    vartype-scalar {set ::bq_v 1; set r [info vartype ::bq_v]; unset ::bq_v; set r}
    ncommands {llength [info commands]}
    commands {lsort [info commands]}
    namespace {list [namespace current] [info level]}
    children {lsort [namespace children ::]}
    library {info library}
    loaded {info loaded}
    executable {info nameofexecutable}
    encoding {encoding system}
    hostname {info hostname}
    pid {string is integer [pid]}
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
OUT BQ|cli|patchlevel|0|8.4.6
OUT BQ|cli|tclversion|0|8.4
OUT BQ|cli|tcl_patchLevel|0|1 8.4.6
OUT BQ|cli|platform|0|osVersion 3.10.0-862.14.4.el7.ve.x86_64 byteOrder littleEndian machine x86_64 platform unix os Linux user root wordSize 4
OUT BQ|cli|vartype|0|{tcl_platform {NOT FOUND}}
OUT BQ|cli|vartype-scalar|0|{bq_v {NOT FOUND}}
OUT BQ|cli|ncommands|0|96
OUT BQ|cli|commands#0|0|_OnProcDefine _OnProcExecEnter _OnProcExecLeave __expand_macro_slave_interp__ _proc after append array auto_execok auto_import auto_load auto_load_index auto_qualify binary bq_emit break case catch cd clock close concat continue encoding eof error eval exec exit expr fblocked fconfigure fcopy file fileevent flush for foreach format gets glob global if incr info interp join lappend lindex linsert list llength load lrange lreplace lsearch lset lsort namespace open package pid pkg_compareExtension pkg_mkIndex proc puts pwd read regexp regsub rename return run scan seek set socket source split string subst switch tclLog tclPkgSetup tclPkgUnknown tell time trace unknown unset update uplevel upvar
OUT BQ|cli|commands#1|0| variable vwait while
OUT BQ|cli|namespace|0|::script 1
OUT BQ|cli|children|0|::istats ::pkg ::script ::tcl ::tmsh
OUT BQ|cli|library|0|/usr/share/compat-tcl8.4/
OUT BQ|cli|loaded|0|
OUT BQ|cli|executable|0|
OUT BQ|cli|encoding|0|identity
OUT BQ|cli|hostname|0|localhost.localdomain
OUT BQ|cli|pid|0|1
OUT BQ|cli|done|1
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
