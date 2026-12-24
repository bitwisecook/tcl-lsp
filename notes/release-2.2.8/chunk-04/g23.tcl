### A1
proc P {body} {uplevel 1 $body}
proc q {} {P {set k 1; puts $k}}
q
### A1b
proc P {body} {uplevel 1 $body}
proc q {} {P {if {1} {puts hi}}}
q
### A2
proc show {} {uplevel 1 {puts $k}}
proc q {} {set k 1; show}
proc r {} {set k 2; show}
q; r
### A2b
proc show {} {uplevel 1 {if {$k > 3} {puts big} else {puts small}}}
proc q {} {set k 1; show}
proc r {} {set k 5; show}
q; r
### B1a
proc f {n} {if {$n == 0} {return -code break}; return [f [expr {$n-1}]]}
puts [catch {foreach i {1 2} {f 2; puts $i}} m]:$m
### B1a2
proc f {n} {if {$n == 0} {return -code return x}; return [f [expr {$n-1}]]}
proc g {} {f 2; return after}
puts [g]
### B1b
proc h {} {return [info level]}
proc f {n} {if {$n == 0} {return [h]}; return [f [expr {$n-1}]]}
puts [f 3]
### B1c
set k 0
proc f {n} {if {$n == 2} {global k}; set k $n; if {$n == 0} {return x}; return [f [expr {$n-1}]]}
f 2; puts $k
### B1d
proc f {n} {if {$n == 0} {return [subst {$k}]}; set k 1; return [f [expr {$n-1}]]}
puts [catch {f 2} m]:$m
### B1d2
proc f {n} {if {$n == 0} {return [expr \$k+1]}; set k 1; return [f [expr {$n-1}]]}
puts [catch {f 2} m]:$m
### B1e
proc h {} {return -code break}
proc f {n} {if {$n == 1} {h}; if {$n == 0} {return x}; return [f [expr {$n-1}]]}
puts [catch {f 2} m]:$m
### B1e2
proc f {n} {if {$n == 1} {::break}; if {$n == 0} {return x}; return [f [expr {$n-1}]]}
puts [catch {f 2} m]:$m
### B1f
proc cmp {a b} {upvar k k; if {[info exists k]} {return -1}; return [string compare $a $b]}
proc f {n} {set r [lsort -command cmp {b a}]; set k 1; if {$n == 0} {return $r}; return [f [expr {$n-1}]]}
puts [f 1]
### B1g
proc h {} {upvar 1 k k; return [info exists k]}
interp alias {} hh {} h
proc f {n} {set r [hh]; set k 1; if {$n == 0} {return $r}; return [f [expr {$n-1}]]}
puts [f 1]
### B1h
proc tr args {puts fire}
proc f {n} {trace add variable n write tr; if {$n == 0} {return x}; return [f [expr {$n-1}]]}
puts [f 2]
### B1i
proc f {n} {foreach v [list [info exists v]] {puts $v}; if {$n == 0} {return x}; return [f [expr {$n-1}]]}
puts [f 2]
### B2
proc p {} { set b 1; foreach i {1 2} { if "$b == 2" break; puts $i } }
p
### B2b
proc p {} { set b 1; foreach i {1 2} { if {$i == 9} {puts n} elseif "$b == 2" continue; puts $i } }
p
### B3
proc p {} { return ok; while {[incr w] < 3} { puts x } }
puts [catch p m]$m
### B5
if {1} {puts a\ }
puts b
