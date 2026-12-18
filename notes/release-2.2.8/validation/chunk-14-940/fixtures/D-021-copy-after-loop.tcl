set ys {}
foreach i {1 2 3 4 5} {
    if {$i % 2} {lappend ys $i}
}
set zs $ys
lappend zs 9
puts [list $ys $zs]
