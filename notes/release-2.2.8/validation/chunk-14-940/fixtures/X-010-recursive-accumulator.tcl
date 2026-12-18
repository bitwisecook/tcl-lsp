proc r {n} {
    set ys {}
    if {$n > 0} {
        foreach i {1 2} {
            if {$i} {lappend ys [r [expr {$n - 1}]]}
        }
    }
    return $ys
}
puts [r 2]
