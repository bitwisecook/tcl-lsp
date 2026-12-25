# #3004: the completion of a substituted command reaches the `catch` around it.
puts [catch {set x [break]} m]
puts [catch {set x [continue]} m]
puts [catch {set x [return 5]} m]$m
puts [catch {set x [return -code 7 z]} m]$m
puts [catch {puts [break]} m]
puts [catch {list a [break]} m]
puts [catch {set x a[break]} m]
puts [catch {set x "[break]"} m]
puts [catch {incr x [break]} m]
puts [catch {expr {[break]}} m]
puts [catch {if {[break]} {}} m]
puts [catch {break} m]
puts [catch {if 1 {break}} m]
proc p {} {catch {set x [break]}}
puts [p]
proc q {} {catch {set x [continue]} m}
puts [q]
proc r {} {foreach i {1 2} {catch {set x [break]} m; puts "$i $m"}; return done}
puts [r]
proc s {} {foreach i {1 2} {set x [break]}; return $i}
puts [s]
proc t {} {set c [catch {foreach i {1 2} {set x [break]}; set y [continue]}]; return $c}
puts [t]
proc u {} {list [catch {break}] [catch {continue}] [catch {return}] [catch {set x [return 3]} v] $v}
puts [u]
foreach i {1 2 3} {catch {set x [break]}; puts $i}
puts [catch {set x [if 1 {break}]}]
proc v {} {catch {set x [if 1 {break}]}}
puts [v]
proc w {} {try {set x [break]} on break {} {return b} on ok {} {return o}}
catch {puts [w]}
puts [catch {set x [break]} m]
puts [catch {set x [lindex a [break]]} m]
puts [catch {set x [string length [break]]} m]
puts [catch {append x [break]} m]
puts [catch {global x; set x [break]} m]
puts [catch {set x(1) [break]} m]
puts [catch {set x [break] ; } m]
puts [catch {set ::x [break]} m]
if 1 {puts [catch {set x [break]} m]}
eval {puts [catch {set x [break]} m]}
puts [catch {error [break]}]
set s {set x [break]}
puts [catch $s m]
puts [catch {eval $s} m]
puts [catch {uplevel #0 $s} m]
puts [catch {if 1 $s} m]
proc p s {uplevel 1 $s}
puts [catch {p $s} m]
puts [catch {namespace eval foo $s} m]
puts [catch {apply [list {} $s]} m]
puts [catch {set x [break]; list} m]
puts [catch {set x [break]
 list} m]
puts [catch {unset -nocomplain x; set x [break]} m]$m,[info exists x]
puts [catch {set x [list [break]]} m]$m,[info exists x]
puts [catch {set x [foo]} m]$m
puts [catch {set x [error e]} m]$m
puts [catch {set x [return -code 9 e]} m]$m
