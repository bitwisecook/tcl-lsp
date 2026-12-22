proc p {x} {try {set n 41; if {[incr n]} {puts $n}} on error {} {}}
p 0
p 1
