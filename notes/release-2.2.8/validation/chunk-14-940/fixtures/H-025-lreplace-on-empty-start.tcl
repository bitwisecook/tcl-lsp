set ys {}
foreach i {1 2 3} {
    set ys [lreplace $ys end end]
    if {$i % 2} {lappend ys $i}
}
puts [llength $ys]
