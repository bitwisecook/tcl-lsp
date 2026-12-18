proc f {} {
    set ys {}
    foreach i {1 2 3} {
        foreach j {1 2} {
            if {$i == $j} {lappend ys $i; break}
        }
    }
    return [llength $ys]
}
puts [f]
