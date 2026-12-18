set ys {}
set total 0
foreach i {1 2 3 4 5} {
    if {$i % 2} {lappend ys $i}
    set total [expr {$total + $i}]
}
puts [list $ys $total]
