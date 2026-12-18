set ys [list a b]
foreach i {1 2 3} {
    if {$i % 2} {lappend ys $i} else {set ys "str$i"}
}
puts $ys
