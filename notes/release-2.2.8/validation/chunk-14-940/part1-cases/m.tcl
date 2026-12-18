proc p {c} {
    set x {}
    foreach i {1 2 3} {
        if {$c} {lappend x $i}
    }
    puts $x
}
