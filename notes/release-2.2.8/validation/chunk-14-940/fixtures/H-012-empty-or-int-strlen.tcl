set n {}
foreach i {1 2 3} {
    if {$i == 2} {set n [expr {$i + 1}]}
}
puts [string length $n]
