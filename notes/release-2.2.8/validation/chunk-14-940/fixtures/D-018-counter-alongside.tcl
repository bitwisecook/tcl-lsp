set ys {}
set n 0
foreach i {1 2 3 4 5} {
    if {$i % 2} {lappend ys $i; incr n}
}
puts [expr {$n + [llength $ys]}]
