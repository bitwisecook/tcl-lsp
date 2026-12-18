set ys {}; set zs {a}
foreach i {1 2 3 4 5} {
    if {$i % 2} {lappend ys $i} else {lappend zs $i}
}
puts [list $ys $zs]
