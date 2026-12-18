set ys [list]
foreach i {1 2 3 4 5} {
    if {$i > 3} break
    if {$i % 2} {
        set ys [concat $ys [list $i]]
    }
}
puts [llength $ys]
