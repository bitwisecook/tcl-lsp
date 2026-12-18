set ys {}
foreach i {1 2 3} {
    if {[info exists ys]} {lappend ys $i} else {set ys {}}
    unset ys
}
