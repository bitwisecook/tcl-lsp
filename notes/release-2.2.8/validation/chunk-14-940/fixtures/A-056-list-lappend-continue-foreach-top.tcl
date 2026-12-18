set ys [list]
foreach i {1 2 3 4 5} {
    if {$i == 2} continue
    if {$i % 2} {
        lappend ys $i
    }
}
puts [llength $ys]
