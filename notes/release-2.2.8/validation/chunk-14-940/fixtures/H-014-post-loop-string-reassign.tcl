set ys {}
foreach i {1 2 3} {
    if {$i % 2} {lappend ys $i}
}
set ys "after"
puts [string length $ys]
