set ys {}
set s ""
foreach i {1 2 3} {
    if {$i % 2} {lappend ys $i}
    append s $i
}
puts [string length $s]
puts [string length $ys]
