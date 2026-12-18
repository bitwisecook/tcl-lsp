set ys {}
foreach i0 {1 2} {
    foreach i1 {1 2} {
        foreach i2 {1 2} {
            foreach i3 {1 2} {
                foreach i4 {1 2} {
                    foreach i5 {1 2} {
                        if {$i5 == 1} {lappend ys $i5}
                    }
                }
            }
        }
    }
}
puts [llength $ys]
