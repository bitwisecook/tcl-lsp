proc add {lv v} {
    upvar 1 $lv l
    lappend l $v
}
set ys {}
foreach i {1 2 3 4} {
    if {$i % 2} {add ys $i}
}
puts [llength $ys]
