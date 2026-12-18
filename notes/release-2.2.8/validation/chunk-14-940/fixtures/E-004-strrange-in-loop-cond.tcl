set ys {}
foreach i {1 2 3} {
    if {$i % 2} {lappend ys $i}
    puts [string range $ys 0 1]
}
