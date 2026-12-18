array set a {x {}}
foreach i {1 2 3} {
    if {$i % 2} {lappend a(x) $i}
}
puts [llength $a(x)]
