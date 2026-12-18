set ys {}
foreach i {1 2 3 4 5} {
    if {$i % 2} {lappend ys $i}
    set ys [lreplace $ys 0 -1 x]
}
puts [llength $ys]
