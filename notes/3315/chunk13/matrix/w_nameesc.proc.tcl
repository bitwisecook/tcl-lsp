proc x {} {return RAN}
proc p {} {
set x VAL
set \$x 1
append \$x 2
lappend \$x 3
puts [set \$x]
set {a b} 1
append {a b} 5
puts ${a b}
set {a($x)} 1
append {a($x)} 2
lappend {a($x)} 3
puts [array names a]
puts [set {a($x)}]
}
p

