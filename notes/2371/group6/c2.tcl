proc p {} {
    set x 1
    if {[info exists x]} {
        unset x
        return $x
    }
}
p
