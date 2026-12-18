set ys {}
set pts {}
foreach pt {{1 2} {3 4} {5 6}} {
    set y [lindex $pt 1]
    lappend ys $y
    lappend pts $pt
}
puts [list $ys $pts]
