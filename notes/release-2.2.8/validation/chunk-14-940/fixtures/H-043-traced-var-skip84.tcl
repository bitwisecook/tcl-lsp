set ys {}
trace add variable ys write {apply {args {}}}
foreach i {1 2 3} {
    if {$i % 2} {lappend ys $i}
}
puts [llength $ys]
