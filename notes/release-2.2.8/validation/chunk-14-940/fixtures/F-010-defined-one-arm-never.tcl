if {[llength $argv] < 0} {
    set ys {}
}
foreach i {1 2 3} {
    if {$i % 2} {lappend ys $i}
}
puts [info exists ys]
