set ys {}
foreach i {1 2 3} {
    if {$i % 2} {lappend ys $i}
    set n [expr {$i * 2}]
    set ys $n
}
puts $ys
