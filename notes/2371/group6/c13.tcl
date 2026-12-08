proc p {} {
    set x 1
    if {[info exists x]} {
        unset x
    } else {
        set x 2
    }
    if {[info exists x]} {
        puts $x
    }
}
p
