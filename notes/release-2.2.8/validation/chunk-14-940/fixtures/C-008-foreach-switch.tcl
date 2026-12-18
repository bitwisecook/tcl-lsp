set ys {}
foreach i {1 2 3 4 5} {
    switch -- $i {
        1 - 3 {
                lappend ys $i
        }
        default {}
    }
}
foreach e $ys {puts $e}
