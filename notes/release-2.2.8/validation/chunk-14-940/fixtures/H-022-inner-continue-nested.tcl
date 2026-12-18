proc f {} {
    set ys {}
    foreach i {1 2 3} {
        foreach j {1 2} {
            if {$i == $j} {continue}
            lappend ys $i
        }
    }
    return [llength $ys]
}
puts [f]
