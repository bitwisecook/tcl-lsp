rename incr plus
proc p {x} {set n 41; if {[plus n]} {if {$n > 0} {puts $n}}}
p 0
p 1
