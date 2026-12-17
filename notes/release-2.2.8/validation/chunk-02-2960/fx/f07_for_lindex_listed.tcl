proc h {} {set names {a b}; for {set i 0} {$i < 2} {incr i} {upvar 1 [lindex $names $i] v; set v 1}}
proc p {} {
    h
    puts $b ;# TARGET
}
p
