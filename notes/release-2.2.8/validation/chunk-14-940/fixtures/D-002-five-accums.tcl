set a {}; set b {}; set c {}; set d {}; set e {}
foreach i {1 2 3 4 5} {
    if {$i % 2} {lappend a $i}
    if {$i == 2} {lappend b $i}
    switch $i {3 {lappend c $i} 4 {lappend d $i} default {lappend e $i}}
}
puts [list [llength $a] [llength $b] [llength $c] [llength $d] [llength $e]]
