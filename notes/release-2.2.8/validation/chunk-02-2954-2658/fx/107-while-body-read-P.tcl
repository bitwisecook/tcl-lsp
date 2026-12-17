proc p {} {
while {[incr i] < 3} {puts $w; set w 1}
}
p
