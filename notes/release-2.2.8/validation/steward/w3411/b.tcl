proc skip {} {return -code continue}
proc p {} {
    set last none
    foreach i {1 2 3} {set last $i; if {$i>1} {skip}; set last x}
    puts $last
}
p
