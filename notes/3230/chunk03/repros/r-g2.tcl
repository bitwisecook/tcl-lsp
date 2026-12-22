rename incr plus
proc p {x} {try {set n 41; if {[plus n]} {puts $n}} on error {} {}}
p 0
p 1
