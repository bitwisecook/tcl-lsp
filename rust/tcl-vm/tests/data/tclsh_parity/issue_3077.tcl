# #3077: `array` orders, refusals and the unset trace of an evaluated element.
foreach k {zeta alpha mid beta q} {set a($k) 1}
puts [array names a]
puts [array get a]
set ::errorCode NONE
puts [list [catch {array bogus a} m] $m $::errorCode]
proc tr args {puts $args}
array set d {x 1 y 2}
trace add variable d unset tr
eval {unset d(x)}
proc p {} {unset ::d(y)}
p
