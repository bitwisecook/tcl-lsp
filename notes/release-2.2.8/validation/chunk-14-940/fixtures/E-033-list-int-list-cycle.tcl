set ys {}
foreach i {1 2 3} {
    if {$i % 2} {lappend ys $i}
    set cnt [expr {[llength $ys] + 0}]
    set ys $cnt
    lappend ys 1
}
