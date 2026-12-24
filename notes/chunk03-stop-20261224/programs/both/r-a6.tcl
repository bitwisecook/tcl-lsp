rename dict d
proc p {x} {set v {k 1}; puts [d incr v k]; puts $v}
p 0
p 1
