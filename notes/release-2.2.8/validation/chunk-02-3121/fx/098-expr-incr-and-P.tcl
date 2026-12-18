proc p {} {
expr {[incr i] < 3 && $i}
}
p
