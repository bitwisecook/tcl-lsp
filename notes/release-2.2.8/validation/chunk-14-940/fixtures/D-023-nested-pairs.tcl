set ys {}
foreach i {1 2 3} {
    foreach j {1 2 3} {
        if {$i == $j} {lappend ys [list $i $j]}
    }
}
puts [llength $ys]
