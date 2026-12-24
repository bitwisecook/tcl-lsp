rename incr plus
proc p {x} {set n 41; puts [plus {*}n]; puts [{*}{plus n}]; puts $n}
p 0
p 1
