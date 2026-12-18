set ys {}
foreach i {1 2 3} {
    switch $i {
        1 {lappend ys $i}
        2 {set ys "two"}
        default {}
    }
}
puts $ys
