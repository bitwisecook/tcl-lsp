if {[llength $argv]} {
    set ys {}
} else {
    set ys [list x]
}
foreach i {1 2 3} {
    if {$i % 2} {lappend ys $i}
}
puts [llength $ys]
