set ys {}
set ys2 {}
foreach i {1 2 3 4} {
    if {$i % 2} {lappend ys $i} else {lappend ys2 $i}
    if {$i == 3} {set tmp $ys; set ys $ys2; set ys2 $tmp}
}
puts [list $ys $ys2]
