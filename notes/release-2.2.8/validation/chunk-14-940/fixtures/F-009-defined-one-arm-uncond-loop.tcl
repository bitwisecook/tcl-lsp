if {[llength $argv] >= 0} {
    set ys {}
}
foreach i {1 2 3} {
    lappend ys $i
}
puts [llength $ys]
