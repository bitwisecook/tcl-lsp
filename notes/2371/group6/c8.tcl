proc p {c} {
    set x 1
    if {[info exists x]} {
        if {$c} {unset x}
        puts $x
    }
}
p 0
