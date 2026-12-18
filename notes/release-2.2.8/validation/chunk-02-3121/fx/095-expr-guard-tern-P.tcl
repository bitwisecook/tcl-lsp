proc p {} {
expr {[info exists x] ? $x : 0}
}
p
