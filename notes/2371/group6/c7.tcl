proc p {c} {
    set x 1
    if {$c && [info exists x]} {
        unset x
    }
    puts $x
}
p 1
