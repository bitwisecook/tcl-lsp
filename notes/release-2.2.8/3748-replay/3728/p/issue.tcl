set log {}
set x {append ::log a; append ::log "b}
puts [catch {eval [list if 1 $x]} m]:$m:$log
set log {}; set i 0
puts [catch {eval [list while {[incr i] < 2} $x]} m]:$m:$log
set log {}; set x {append ::log a; append ::log [b}
puts [catch {eval [list if 1 $x]} m]:$m:$log
set log {}; set x {append ::log a; append ::log "b}
puts [catch {if 1 $x} m]:$m:$log
set log {}
puts [catch {eval $x} m]:$m:$log
