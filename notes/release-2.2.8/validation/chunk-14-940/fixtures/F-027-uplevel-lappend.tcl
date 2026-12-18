set ys {}
foreach i {1 2 3 4} {
    if {$i % 2} {uplevel 0 [list lappend ys $i]}
}
puts [llength $ys]
