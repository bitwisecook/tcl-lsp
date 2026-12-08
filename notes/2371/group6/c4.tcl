proc p {} {
    set x 1
    unset x
    if {[info exists x]} {
        puts $x
    }
}
p
