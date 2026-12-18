set ys {}
foreach i {1 2} {
    if {$i} {lappend ys $i} else {unset ys; set ys {}}
}
puts [llength $ys]
