proc p {} {
    while {![info exists x]} {puts $x; break}
}
p
