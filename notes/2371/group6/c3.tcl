proc p {} {
    set x 1
    if {[info exists x]} {
        puts $x
    }
}
p
