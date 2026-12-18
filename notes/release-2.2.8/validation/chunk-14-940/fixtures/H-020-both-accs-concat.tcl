set ys {}
set zs {}
foreach i {1 2 3} {
    if {$i % 2} {lappend ys $i} else {lappend zs $i}
}
puts [llength [concat $ys $zs]]
