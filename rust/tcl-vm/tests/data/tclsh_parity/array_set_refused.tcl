# `array set` names the element whose write trace refuses it.
proc no args {error no}
array set a {}; trace add variable a write no
puts [catch {array set a {x 1 y 2}} m]|$m|[lsort [array names a]]
array set b {}; trace add variable b(y) write no
puts [catch {array set b {x 1 y 2}} m]|$m|[lsort [array names b]]
proc p {} {upvar #0 a z; catch {array set z {q 1}} m; puts $m; upvar #0 b(y) w; catch {set w 3} m; puts $m; catch {foreach z(q) 1 {}} m; puts $m; catch {lassign 5 z(r)} m; puts $m}
p
