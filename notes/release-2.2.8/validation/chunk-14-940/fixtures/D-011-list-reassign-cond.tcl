set ys {}
foreach i {1 2 3 4 5} {
    if {$i == 3} {set ys [list x y]}
    if {$i % 2} {lappend ys $i}
}
puts [llength $ys]
