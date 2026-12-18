set ys {}
foreach i {1 2} {
    foreach j {1 2} {
        foreach k {1 2} {
            foreach l {1 2} {
                foreach m {1 2} {
                    foreach n {1 2} {
                        foreach o {1 2} {
                            foreach p {1 2} {
                                if {$i == $p} {lappend ys $i}
                            }
                        }
                    }
                }
            }
        }
    }
}
puts [llength $ys]
