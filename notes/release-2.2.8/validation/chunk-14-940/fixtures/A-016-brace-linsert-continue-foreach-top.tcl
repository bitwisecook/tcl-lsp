set ys {}
foreach i {1 2 3 4 5} {
    if {$i == 2} continue
    if {$i % 2} {
        set ys [linsert $ys end $i]
    }
}
puts [llength $ys]
