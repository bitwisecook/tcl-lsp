set a {}; set b {}; set c {}
foreach i {1 2 3 4 5} {
    if {$i % 2} {lappend a $i} elseif {$i == 2} {lappend b $i}
    if {$i > 3} {lappend c $i}
}
puts [list [llength $a] [llength $b] [llength $c]]
