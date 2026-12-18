set ys {}
foreach i {1 2 3 4 5} {
    lappend ys $i
}
puts [regexp {1} $ys]
