rename incr plus
proc p {x} {set n 41; if {$x} {try {set y [plus n]} on error {} {}; puts $n}}
p 0
p 1
