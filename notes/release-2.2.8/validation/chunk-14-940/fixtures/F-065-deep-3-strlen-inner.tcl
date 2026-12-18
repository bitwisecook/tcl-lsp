set ys {}
foreach i {1 2 3} {
    foreach j {1 2 3} {
        if {$j == 1} {lappend ys $j}
        foreach k {1 2} {
            puts [string length $ys]
        }
    }
}
