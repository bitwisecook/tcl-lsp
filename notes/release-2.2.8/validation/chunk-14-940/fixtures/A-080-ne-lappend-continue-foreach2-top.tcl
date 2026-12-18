set ys {a b}
foreach {i j} {1 2 3 4 5 6} {
    if {$i == 2} continue
    if {$i % 2} {
        lappend ys $i
    }
}
puts [llength $ys]
