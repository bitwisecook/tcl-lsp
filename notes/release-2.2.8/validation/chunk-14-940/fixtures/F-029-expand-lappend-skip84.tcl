set ys {}
foreach i {1 2 3 4} {
    if {$i % 2} {lappend ys {*}{a b}}
}
puts [llength $ys]
