# A failed trace on an aliased element, and aliases to an element that is gone.
proc no {args} {puts $args; error no}
array set a {x 1}
upvar #0 a(x) link
trace add variable link {read write} no
proc show {script} {puts "$script: [catch {uplevel #0 $script} m] $m $::errorCode"; if {[info tclversion] >= 8.6} {puts $::errorInfo}}
show {set link}
show {set link 2}
show {append link 2}
show {lappend link 2}
show {incr link}
show {foreach link 1 {}}
show {scan 1 %d link}
show {array set link {a 1}}
show {set a(x) 2}
proc p {} {upvar #0 a(x) local; set local 1}
show p
trace remove variable link {read write} no
trace add variable link unset {puts}
show {unset link}
proc links {} {upvar #0 gone local; puts [catch {upvar 0 local other} m]$m}
array set b {k 1}; upvar #0 b(k) gone
unset b(k)
show {upvar 0 gone again}
array set c {k 1}; upvar #0 c(k) gone
unset c
show {upvar 0 gone copy}
show {upvar #0 gone copy(k)}
show {namespace eval q {upvar 0 ::gone copy}}
links
