# Interpreter identity: on-box tclsh 8.5

## Question

plan Q11: is the interpreter that runs tmsh `cli script` objects the `scriptd` build of f5-tcl (the iApp and iCall interpreter), or a third build? Item 301 models it. Known differences on record are in `tcl_platform` and `info vartype`. Each context runs the same probe body: patch level, `tcl_platform`, whether `info vartype` exists, the command count and list, the current namespace and level, `info library`, `info loaded` and the executable.

Filed under [scriptd-interpreter-identity](../bigip/questions/scriptd-interpreter-identity.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the on-box `tclsh8.5` context. The script below was copied to the appliance and run.

The probe body is identical in every context of this set; only the wrapper and the emitter differ. Each labelled script runs under `catch` with `eval`.

## Script

```tcl-visible
proc bq_emit {label value} { regsub -all {[\r\n]+} $value { / } value; puts "BQ|tclsh|$label|$value" }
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
```

## Results

### BIG-IP 21.1.0.1 build 0.0.26, on-box `tclsh8.5`

- Recorded version: BIG-IP 21.1.0.1 build 0.0.26
- Recorded input channel: process standard output
- Exit status: decoded below
- Standard output: decoded below
- Standard error: Not recorded
- Recorded result:

```text-visible
RUN rc=0
OUT BQ|tclsh|patchlevel|0|8.5.13
OUT BQ|tclsh|tclversion|0|8.5
OUT BQ|tclsh|tcl_patchLevel|0|1 8.5.13
OUT BQ|tclsh|platform|0|osVersion 3.10.0-862.14.4.el7.ve.x86_64 pointerSize 8 byteOrder littleEndian threaded 1 machine x86_64 platform unix os Linux user root wordSize 8
OUT BQ|tclsh|vartype|1|unknown or ambiguous subcommand "vartype": must be args, body, cmdcount, commands, complete, default, exists, frame, functions, globals, hostname, level, library, loaded, locals, nameofexecutable, patchlevel, procs, script, sharedlibextension, tclversion, or vars
OUT BQ|tclsh|vartype-scalar|1|unknown or ambiguous subcommand "vartype": must be args, body, cmdcount, commands, complete, default, exists, frame, functions, globals, hostname, level, library, loaded, locals, nameofexecutable, patchlevel, procs, script, sharedlibextension, tclversion, or vars
OUT BQ|tclsh|ncommands|0|93
OUT BQ|tclsh|commands|0|after append apply array auto_execok auto_import auto_load auto_load_index auto_qualify binary bq_emit break case catch cd chan clock close concat continue dict encoding eof error eval exec exit expr fblocked fconfigure fcopy file fileevent flush for foreach format gets glob global if incr info interp join lappend lassign lindex linsert list llength load lrange lrepeat lreplace lreverse lsearch lset lsort namespace open package pid proc puts pwd read regexp regsub rename return scan seek set socket source split string subst switch tclLog tell time trace unknown unload unset update uplevel upvar variable vwait while
OUT BQ|tclsh|namespace|0|:: 0
OUT BQ|tclsh|children|0|::tcl
OUT BQ|tclsh|library|0|/usr/share/tcl8.5
OUT BQ|tclsh|loaded|0|
OUT BQ|tclsh|executable|0|/usr/bin/tclsh8.5
OUT BQ|tclsh|encoding|0|iso8859-1
OUT BQ|tclsh|hostname|0|localhost.localdomain
OUT BQ|tclsh|pid|0|1
OUT BQ|tclsh|done|1
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
