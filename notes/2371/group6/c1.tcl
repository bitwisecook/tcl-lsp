proc p {} {
    set x 1
    if {[info exists x]} {
        unset -nocomplain x
        puts $x
    }
}
p
