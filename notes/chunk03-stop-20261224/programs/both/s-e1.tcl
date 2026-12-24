rename incr plus
proc p {x} {set m 7; set n $m; if {$x} {puts [plus m]; puts $n}; puts $m}
p 0
p 1
