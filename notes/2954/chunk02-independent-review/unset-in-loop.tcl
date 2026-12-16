proc p {} {
    set x 1; while {[info exists x]} {unset x; puts $x; break}
}
p
