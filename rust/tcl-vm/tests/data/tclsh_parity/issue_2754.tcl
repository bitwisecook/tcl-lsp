# #2754: 9.1's `timer`, over the queue `after` uses, and `clock monotonic`.
# tclsh 9.1.0's `timer info id` never returns for an event that is not the
# first of its queue, so only first events are asked for here.
proc t s {set c [catch {uplevel #0 $s} m]; puts "$s -> $c $m"; if {$c} {puts "[list $::errorCode] $::errorInfo"}}
if {[catch {package vcompare 1 1}] || [info tclversion] < 9.1} {t {timer in 0 us x}; exit}
t timer
t {timer x}
t {timer i}
t {timer at}
t {timer at x us y}
t {timer at 1 q y}
t {timer at 1 m y}
t {timer at 1 mill}
t {timer in 1 micro}
t {timer in 9223372036854775807 us y}
t {timer in 9223372036854775807 s y}
t {timer at 9223372036854775 ms y}
t {timer in 9223372036854775807 ms y}
t {timer at 9223372036854775807 us {set a "b c"}}
t {timer info after#0}
t {after info after#0}
t {timer idle}
t {timer idle a b}
t {timer idle {lappend ::l idle}}
t {timer in -5 s {lappend ::l in}}
t {timer at 0 seconds {lappend ::l at}}
t {timer at -1 seconds {lappend ::l at-}}
t {timer in 0 us {lappend ::l in2}}
t {timer info}
t {after info}
t {timer info after#1}
t {lindex [timer info after#2] 1}
t {timer info after#99}
t {timer info foo}
t {timer info a b}
t {timer cancel}
t {timer cancel {lappend ::l at}}
t {timer cancel after#99}
t {timer cancel after#0}
t {timer info}
t update
t {set l}
t {timer info}
t {timer sleep}
t {timer sleep f 1}
t {timer sleep for}
t {timer sleep for x}
t {timer sleep for 1}
t {timer sleep for 1 us}
t {timer sleep for 1 hours}
t {timer sleep until 1}
t {timer sleep until 9223372036854775807}
t {timer sleep for 1 us 3}
t {set a [clock microseconds]; timer sleep until [expr {$a+30000}] us; expr {[clock microseconds]-$a >= 30000}}
t {set a [clock monotonic]; timer sleep for 30; expr {[clock monotonic]-$a >= 30000}}
t {set a [clock monotonic]; set i [timer in 100 s x]; set b [lindex [timer info $i] 2]; after cancel $i; expr {$b >= $a+100000000 && $b < $a+101000000}}
t {set l {}; timer at [expr {[clock microseconds]+20000}] us {lappend l w; set done 1}; timer in 5 ms {lappend l m}; vwait done; set l}
t {set l {}; after 0 {lappend l a}; timer in 0 us {lappend l b}; after idle {lappend l c}; timer idle {lappend l d}; update; set l}
t {proc bgerror m {puts "$m|$::errorInfo"}; timer in 0 us {error boo}; timer idle {error bam}; update}
t {timer s for 1}
t {timer ca after#1}
t {after 9223372036854775807 x}
t {after 9223372036854775807}
t {clock monotonic a}
t {rename timer tt; tt at}
t {tt q}
t {tt}
t {rename tt timer}
t {interp alias {} zz {} timer in; zz 1}
t {timer info after#0x}
t {timer cancel after#0x}
interp create k
t {k eval {timer in 1 s x}; k eval {llength [timer info]}}
t {timer info}
