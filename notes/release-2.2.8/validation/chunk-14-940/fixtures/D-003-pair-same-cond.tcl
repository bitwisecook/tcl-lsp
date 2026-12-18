set ys {}; set zs {}
foreach i {1 2 3 4 5} {
    if {$i % 2} {lappend ys $i; lappend zs [list $i $i]}
}
puts [list $ys $zs]
