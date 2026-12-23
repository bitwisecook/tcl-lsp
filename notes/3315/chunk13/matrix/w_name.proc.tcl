proc x {} {return RAN}
proc p {} {
set x VAL
set {n0$x} 1
append {n0$x} 2
lappend {n0$x} 3
incr {i0$x}
puts [set {n0$x}]
set {n1$x} 1
append {n1$x} 2
lappend {n1$x} 3
incr {i1$x}
puts [set {n1$x}]
}
p

