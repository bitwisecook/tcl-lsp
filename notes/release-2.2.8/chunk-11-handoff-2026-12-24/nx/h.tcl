proc pure {a b} {string compare $a $b}
proc p {} {set n 1; puts [lsort -command $c {b a}]; set n 5; puts $n}
p
