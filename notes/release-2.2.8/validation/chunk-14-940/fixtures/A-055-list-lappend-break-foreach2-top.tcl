set ys [list]
foreach {i j} {1 2 3 4 5 6} {
    if {$i > 3} break
    if {$i % 2} {
        lappend ys $i
    }
}
puts [llength $ys]
