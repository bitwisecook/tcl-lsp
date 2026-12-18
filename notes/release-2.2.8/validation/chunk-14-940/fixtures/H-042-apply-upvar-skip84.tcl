set ys {}
apply {{} {
    upvar 1 ys acc
    foreach i {1 2 3} {
        if {$i % 2} {lappend acc $i}
    }
}}
puts [llength $ys]
