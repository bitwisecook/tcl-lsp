proc p {} {
proc p2 {} {upvar 1 y y; set y 5}
proc p1 {} {p2; puts $y}
p1
}
p
