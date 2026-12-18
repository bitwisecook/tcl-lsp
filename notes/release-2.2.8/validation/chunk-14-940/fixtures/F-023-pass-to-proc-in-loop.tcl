proc cnt {l} {return [llength $l]}
set ys {}
foreach i {1 2 3 4} {
    if {$i % 2} {lappend ys $i}
    puts [cnt $ys]
}
