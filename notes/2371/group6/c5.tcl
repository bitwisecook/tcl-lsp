proc p {} {
    set x 1
    if {[info exists x]} {
        unset x
        set x 2
        puts $x
    }
}
p
