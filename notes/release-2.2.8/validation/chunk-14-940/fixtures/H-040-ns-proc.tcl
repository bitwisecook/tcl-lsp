namespace eval n {
    proc f {} {
        set ys {}
        foreach i {1 2 3} {
            if {$i % 2} {lappend ys $i}
        }
        return $ys
    }
}
puts [n::f]
