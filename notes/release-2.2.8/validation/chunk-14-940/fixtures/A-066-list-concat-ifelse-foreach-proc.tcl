proc run {} {
    set ys [list]
    foreach i {1 2 3 4 5} {
        if {$i > 2} {
            set ys [concat $ys [list $i]]
        } else {
            set other $i
        }
    }
    return [llength $ys]
}
puts [run]
