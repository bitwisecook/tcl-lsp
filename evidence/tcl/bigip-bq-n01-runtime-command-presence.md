# F5-N01: which stock Tcl commands exist in TMM at run time

## Question

`experiments/name-handling/f5/REQUEST.md` F5-N01: which stock Tcl commands exist in the TMM interpreter at run time, independent of whether the rule loader accepts them literally?

Filed under [f5-name-handling-request](../bigip/questions/f5-name-handling-request.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the TMM `RULE_INIT` context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The names are inside a braced list held in a variable, so the loader does not check them.

## Script

```tcl-visible
ltm rule /Common/bnc_rq {
when RULE_INIT {
set bq_obs {
    exists {set out {}; foreach c {after append array binary break case catch cd clock close concat continue dict encoding eof error eval exec exit expr fblocked fconfigure fcopy file fileevent flush for foreach format gets glob global history if incr info interp join lappend lassign lindex linsert list llength load lrange lrepeat lreplace lsearch lset lsort namespace open package pid proc puts pwd read regexp regsub rename return scan seek set socket source split string subst switch tell time trace unknown unset update uplevel upvar variable vwait while apply chan coroutine} { lappend out $c [llength [info commands ::$c]] }; set out}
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
LOG BQ|tmm0|done|1
LOG BQ|tmm0|exists#0|0|after 1 append 1 array 1 binary 1 break 1 case 1 catch 1 cd 0 clock 1 close 1 concat 1 continue 1 dict 0 encoding 0 eof 1 error 1 eval 1 exec 0 exit 0 expr 1 fblocked 1 fconfigure 0 fcopy 1 file 0 fileevent 1 flush 1 for 1 foreach 1 format 1 gets 1 glob 0 global 1 history 0 if 1 incr 1 info 1 interp 1 join 1 lappend 1 lassign 0 lindex 1 linsert 1 list 1 llength 1 load 0 lrange 1 lrepeat 0 lreplace 1 lsearch 1 lset 1 lsort 1 namespace 1 open 0 package 1 pid 1 proc 1 puts 1 pwd 0 read 1 regexp 1 regsub 1 rename 1 return 1 scan 1 seek 1 set 1 socket 0 source 0 split 1 string 1 subst 1 switch 1 tell 1 time 1 trace 1 unknown 0 unset 1 update 1 uplevel 1 upvar 1 variable 1 vwait 1 while 1 apply 0⟦SPACE⟧
LOG BQ|tmm0|exists#1|0|chan 0 coroutine 0
LOG BQ|tmm1|done|1
LOG BQ|tmm1|exists#0|0|after 1 append 1 array 1 binary 1 break 1 case 1 catch 1 cd 0 clock 1 close 1 concat 1 continue 1 dict 0 encoding 0 eof 1 error 1 eval 1 exec 0 exit 0 expr 1 fblocked 1 fconfigure 0 fcopy 1 file 0 fileevent 1 flush 1 for 1 foreach 1 format 1 gets 1 glob 0 global 1 history 0 if 1 incr 1 info 1 interp 1 join 1 lappend 1 lassign 0 lindex 1 linsert 1 list 1 llength 1 load 0 lrange 1 lrepeat 0 lreplace 1 lsearch 1 lset 1 lsort 1 namespace 1 open 0 package 1 pid 1 proc 1 puts 1 pwd 0 read 1 regexp 1 regsub 1 rename 1 return 1 scan 1 seek 1 set 1 socket 0 source 0 split 1 string 1 subst 1 switch 1 tell 1 time 1 trace 1 unknown 0 unset 1 update 1 uplevel 1 upvar 1 variable 1 vwait 1 while 1 apply 0⟦SPACE⟧
LOG BQ|tmm1|exists#1|0|chan 0 coroutine 0
LOG BQ|tmm2|done|1
LOG BQ|tmm2|exists#0|0|after 1 append 1 array 1 binary 1 break 1 case 1 catch 1 cd 0 clock 1 close 1 concat 1 continue 1 dict 0 encoding 0 eof 1 error 1 eval 1 exec 0 exit 0 expr 1 fblocked 1 fconfigure 0 fcopy 1 file 0 fileevent 1 flush 1 for 1 foreach 1 format 1 gets 1 glob 0 global 1 history 0 if 1 incr 1 info 1 interp 1 join 1 lappend 1 lassign 0 lindex 1 linsert 1 list 1 llength 1 load 0 lrange 1 lrepeat 0 lreplace 1 lsearch 1 lset 1 lsort 1 namespace 1 open 0 package 1 pid 1 proc 1 puts 1 pwd 0 read 1 regexp 1 regsub 1 rename 1 return 1 scan 1 seek 1 set 1 socket 0 source 0 split 1 string 1 subst 1 switch 1 tell 1 time 1 trace 1 unknown 0 unset 1 update 1 uplevel 1 upvar 1 variable 1 vwait 1 while 1 apply 0⟦SPACE⟧
LOG BQ|tmm2|exists#1|0|chan 0 coroutine 0
LOG BQ|tmm3|done|1
LOG BQ|tmm3|exists#0|0|after 1 append 1 array 1 binary 1 break 1 case 1 catch 1 cd 0 clock 1 close 1 concat 1 continue 1 dict 0 encoding 0 eof 1 error 1 eval 1 exec 0 exit 0 expr 1 fblocked 1 fconfigure 0 fcopy 1 file 0 fileevent 1 flush 1 for 1 foreach 1 format 1 gets 1 glob 0 global 1 history 0 if 1 incr 1 info 1 interp 1 join 1 lappend 1 lassign 0 lindex 1 linsert 1 list 1 llength 1 load 0 lrange 1 lrepeat 0 lreplace 1 lsearch 1 lset 1 lsort 1 namespace 1 open 0 package 1 pid 1 proc 1 puts 1 pwd 0 read 1 regexp 1 regsub 1 rename 1 return 1 scan 1 seek 1 set 1 socket 0 source 0 split 1 string 1 subst 1 switch 1 tell 1 time 1 trace 1 unknown 0 unset 1 update 1 uplevel 1 upvar 1 variable 1 vwait 1 while 1 apply 0⟦SPACE⟧
LOG BQ|tmm3|exists#1|0|chan 0 coroutine 0
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
