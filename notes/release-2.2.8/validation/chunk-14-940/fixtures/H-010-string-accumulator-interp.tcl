set s {}
foreach i {1 2 3} {
    if {$i % 2} {set s "$s$i,"}
}
puts [string length $s]
