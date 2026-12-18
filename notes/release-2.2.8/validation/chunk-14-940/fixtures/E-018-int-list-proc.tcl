proc p {c} {
    set x 1
    foreach i {1 2 3} {
        if {$c} {set x [list a b]}
    }
    puts [llength $x]
}
p 1
