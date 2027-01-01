# #2754: 9.1's `timer`, and the callbacks one turn of the event loop runs.
proc t s {set ::errorCode NONE; set c [catch {uplevel #0 $s} m]; puts "$s -> $c <$m>[expr {$c == 1 ? " $::errorCode" : {}}]"}
proc clear {} {foreach i [after info] {after cancel $i}; set ::L {}}
# Every timer that is due runs before the wait looks at its variable, one
# registered meanwhile does not, and then every idle callback does.
clear; after 1 {lappend L a}; after 2 {lappend L b}; after 3 {lappend L c; after 0 {lappend L late}}; after 20
vwait L; puts $L; vwait L; puts $L
clear; set x 1; set y 1; after idle {incr x; after idle {incr x; after idle {incr x}}}; after idle {incr y}
vwait x; puts "$x $y"; update idletasks; puts $x
clear; after 1 {lappend L a; after cancel $b}; set b [after 2 {lappend L b}]; after 3 {lappend L c}; after idle {lappend L idle}; after 20
vwait L; puts $L; vwait L; puts $L
# A callback that turns the loop itself runs what its own turn had left.
clear; after 1 {lappend L a; update; lappend L end}; after 2 {lappend L b}; after 20; vwait L; puts $L
clear; after idle {lappend L a; update; lappend L end}; after idle {lappend L b}; vwait L; puts $L
clear; after 1 {lappend L a}; after idle {lappend L idle}; after 20; update idletasks; puts $L; update; puts $L
clear; proc again {} {if {[incr ::n] < 5} {after 0 again}}; set n 0; after 0 again; after 5; update; while {$n < 5} {vwait n}; puts $n
foreach i [after info] {after cancel $i}
if {[info tclversion] < 9.1} {foreach x {timer {timer in 1 ms {}} {timer info} ::tcl::timer::in} {t $x}; exit}
foreach x {
    timer {timer bogus} {timer in} {timer in 1} {timer in 1 ms} {timer in x ms {}} {timer in 1 bogus {}} {timer in 1 m {}} {timer in 1 ms a b}
    {timer at} {timer at 1 s} {timer at x s {}} {timer idle} {timer idle a b} {timer sleep} {timer sleep for} {timer sleep bogus 1} {timer sleep fo 1} {timer sleep for x}
    {timer sleep for 1 mi} {timer sleep for 1 mil} {timer sleep for 1 u} {timer sleep for -5} {timer sleep until 0} {timer sleep until 5 s} {timer sl for 0}
    {timer cancel} {timer cancel nosuch} {timer cancel a b} {timer info nosuch} {timer info a b} {timer info} {timer i 1 ms {}} {timer c nosuch}
    {timer in 9223372036854775807 s {}} {timer at 9223372036854775807 s {}} {timer in 9223372036854775807 us {}} {timer in 99999999999999999999 us {}}
    {timer sleep for 9223372036854775807 s} {timer in 9223372036855 s {}} {timer at 9223372036854 s {}}
    {after 9223372036854775 {}} {after 9223372036854775} {after 9223372036854775807 {}} {after 99999999999999999999 {}}
} {t $x}
t {after [expr {(2**63 - 1 - [clock monotonic]) / 1000 + 1000}] {}}
t {string match after#* [after [expr {(2**63 - 1 - [clock monotonic]) / 1000 - 10000}] {}]}
# Monotonic timers come before wall-clock ones and idle callbacks last.
clear; set us [clock microseconds]
timer at $us us {lappend L at}; timer in 120 ms {lappend L in120}; after 60 {lappend L after60}; timer in 30000 us {lappend L in30000}; timer at [expr {$us - 5}] us {lappend L before}
timer in -1 s {lappend L neg}; timer idle {lappend L idle}; timer at [expr {$us + 3000000000}] us {lappend L never}
after 150; vwait L; puts $L; vwait L; puts $L
clear; timer in 1 ms {lappend L in; timer at 0 s {lappend L at}; timer in 0 us {lappend L next}}; timer sleep for 5; vwait L; puts $L; vwait L; puts $L
# Both commands cancel and describe each other's callbacks.
clear; set i [timer in 100 s {list a b}]; lassign [timer info $i] s k w; puts "$s|$k|[string is wideinteger -strict $w]|[after info $i]"; after cancel $i; t {timer info}
set i [after 100000 {list a b}]; puts [lrange [timer info $i] 0 1]; timer cancel $i; t {after info}
set i [timer at 99999999999 s later]; puts [timer info $i]; puts [after info $i]; after cancel later; t {timer info}
set i [timer idle {set z 1}]; puts [timer info $i]; puts [after info $i]; timer cancel $i; t {timer info}
set a [clock monotonic]; timer sleep for 15; puts [expr {[clock monotonic] - $a >= 15000}]
set a [clock microseconds]; timer sleep until [expr {$a + 15000}] us; puts [expr {[clock microseconds] - $a >= 15000}]
proc bg {m o} {lappend ::L "bg $m"}; interp bgerror {} bg; clear; timer in 1 ms {error boo}; vwait L; puts $L
# It is an ensemble like the others.
foreach x {
    {namespace ensemble exists timer} {namespace ensemble configure timer -map} {info cmdtype timer} {namespace exists ::tcl::timer} {lsort [info commands ::tcl::timer::*]}
    {::tcl::timer::cancel nosuch} {::tcl::timer::in 1} {::tcl::timer::sleep for 0}
} {t $x}
proc hi {} {return hello}; namespace ensemble configure timer -map [dict merge [namespace ensemble configure timer -map] {hi ::hi}]; t {timer hi}; t {timer cancel x}; t {timer nope}
t {interp create -safe s; s eval {timer info}}
