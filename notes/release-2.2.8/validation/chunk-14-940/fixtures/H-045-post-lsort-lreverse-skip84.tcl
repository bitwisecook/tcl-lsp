set ys {}
foreach i {1 2 3} {
    if {$i % 2} {lappend ys $i}
}
set zs [lsort $ys]
set ws [lreverse $zs]
puts $ws
