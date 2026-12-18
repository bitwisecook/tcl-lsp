proc p {} {
expr {[info exists x] && $x}
}
p
