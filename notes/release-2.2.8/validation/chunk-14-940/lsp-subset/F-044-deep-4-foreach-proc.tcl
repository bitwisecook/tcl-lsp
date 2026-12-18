proc deep {} {
    set out {}
    foreach a {1 2} {
        foreach b {1 2} {
            foreach c {1 2} {
                foreach d {1 2} {
                    if {$a == $b && $c != $d} {lappend out [list $a $b $c $d]}
                }
            }
        }
    }
    return [llength $out]
}
puts [deep]
