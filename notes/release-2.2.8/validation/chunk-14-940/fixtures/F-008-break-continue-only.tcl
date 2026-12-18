set ys {}
foreach i {1 2 3} {
    if {$i == 2} {continue}
    if {$i == 3} {break}
    lappend ys $i
}
puts [llength $ys]
