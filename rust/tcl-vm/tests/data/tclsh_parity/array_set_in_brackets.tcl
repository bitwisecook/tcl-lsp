# #3573: the array set error where its bracket shares a word with other text
proc t1 {} {set a 5; puts [catch {array set a {k 1 j 2}} m]:$m}
proc t2 {} {set a 5; puts [list [catch {array set a {k 1}} m] $m]}
proc t3 {} {set a 5; puts "[catch {array set a {k 1}} m] $m"}
proc t4 {} {set a 5; set r x[catch {array set a {k 1}} m]; puts $r:$m}
proc t5 {} {set a 5; set k {k 1}; puts [list [catch {array set a $k} m] $m]}
proc t6 {} {set a 5; if {[catch {array set a {k 1}} m]} {puts $m}}
proc t7 {} {set a 5; catch {puts [array set a {k 1}]} m; puts $m}
proc t8 {} {set a 5; catch {puts x[array set a {k 1}]} m; puts $m}
proc t9 {} {set a 5; catch {set q [array set a {k 1}]} m; puts $m}
proc t10 {} {set a 5; puts [string length [catch {array set a {k 1}} m]]:$m}
proc t11 {} {set a 5; puts [list [catch {puts [array set a {k 1}]} m] $m]}
proc t12 {} {set a 5; puts [catch {set n a; array set $n {k 1}} m]:$m}
proc t13 {} {set a 5; puts [catch {array set a {}} m]:$m; puts [catch {array set a x} m]:$m}
proc t14 {} {set a 5; puts [catch {eval {array set a {k 1}}} m]:$m}
proc t15 {} {set a 5; return x[catch {array set a {k 1}} m]:$m}
proc t16 {} {set a 5; set l {}; lappend l [catch {array set a {k 1}} m] $m; puts $l}
proc t17 {} {set a 5; puts [expr {[catch {array set a {k 1}} m]+1}]:$m}
proc t18 {} {set a 5; puts [catch {array set ::zz {k 1}} m]:$m}
proc t19 {} {set a 5; puts [catch {array set a {k 1}; set q 1} m]:$m}
proc t20 {} {set a 5; while {[catch {array set a {k 1}} m] == 0} {}; puts $m}
proc t21 {} {set a 5; switch [catch {array set a {k 1}} m] {1 {puts $m}}}
set zz 1
for {set i 1} {$i <= 21} {incr i} {puts "t$i [t$i] [string map [list \n |] $errorInfo]"}
puts [catch {array set zz {k 1 j 2}} m]:$m
