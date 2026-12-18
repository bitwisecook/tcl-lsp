set ys {}
foreach a {1 2 3} b {4 5 6} {
    if {$a < 3} {lappend ys [list $a $b]}
}
puts [llength $ys]
