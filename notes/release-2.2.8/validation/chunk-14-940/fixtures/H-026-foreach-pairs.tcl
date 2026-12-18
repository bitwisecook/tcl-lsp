set ys {}
foreach {a b} {1 2 3 4} {
    if {$a < 3} {lappend ys [list $a $b]}
}
puts [llength $ys]
