proc p {} {
proc q {} {upvar 1 x x; puts $x}
q
}
p
