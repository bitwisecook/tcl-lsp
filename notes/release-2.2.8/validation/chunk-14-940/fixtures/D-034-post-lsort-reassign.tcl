set ys {}
foreach i {1 2 3 4 5} {
    if {$i % 2} {lappend ys $i}
}
puts [llength [lsort $ys]]
set ys [lsort -unique $ys]
puts [llength $ys]
