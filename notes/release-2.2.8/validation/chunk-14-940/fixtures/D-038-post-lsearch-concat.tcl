set ys {}
foreach i {1 2 3 4 5} {
    if {$i % 2} {lappend ys $i}
}
puts [lsearch -exact $ys 3]
puts [llength [concat $ys $ys]]
