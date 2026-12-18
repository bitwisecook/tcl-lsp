set ys {}
foreach i {1 2 3} {
    foreach j {1 2 3} {
        foreach k {1 2} {
            if {$k == 1} {lappend ys $k}
        }
        set ys "$ys!"
    }
}
puts [llength $ys]
