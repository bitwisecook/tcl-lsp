set ys {}
foreach i {1 2 3} {
    foreach j {1 2} {
        if {$j == 1} {lappend ys $i}
        set ys [string toupper $ys]
    }
}
puts $ys
