proc h {l} {for {set i 0} {$i < [llength $l]} {incr i} {upvar 1 [lindex $l $i] v; set v 1}}
proc p {} {
    h {a b}
    puts $c ;# TARGET
}
p
