set ys {}
foreach i {1 2 3 4 5} {
    if {$i % 2} {lappend ys $i}
}
set d [dict create items $ys]
puts [dict get $d items]
