set ys {}
foreach i {1 2 3 4 5} {
    if {$i % 2} {lappend ys $i}
}
lassign $ys a b
puts [list $a $b]
