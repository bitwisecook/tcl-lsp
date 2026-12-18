set ys {}
foreach i {1 2 3 4 5} {
    if {$i % 2} {lappend ys $i}
}
if {[llength $ys]} {puts nonempty}
while {[llength $ys]} {set ys [lrange $ys 1 end]}
