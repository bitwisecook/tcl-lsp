set ys {}
foreach i0 {1 2} {
    foreach i1 {1 2} {
        foreach i2 {1 2} {
            foreach i3 {1 2} {
                foreach i4 {1 2} {
                    foreach i5 {1 2} {
                        foreach i6 {1 2} {
                            foreach i7 {1 2} {
                                foreach i8 {1 2} {
                                    foreach i9 {1 2} {
                                        if {$i9 == 1} {lappend ys $i9}
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
puts [llength $ys]
