set ys {}
foreach i {1 2 3 4} {
    set ys2 $ys
    if {$i % 2} {lappend ys2 $i}
    set ys $ys2
}
puts [llength $ys]
