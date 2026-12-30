proc p {} {set a 5; catch {array set a {k 1 j 2}} m; puts $m}
proc q {} {set a 5; set r [catch {array set a {k 1 j 2}} m]; puts $r:$m}
proc r {} {set a 5; puts [catch {array set a {}} m]:$m}
p;q;r
