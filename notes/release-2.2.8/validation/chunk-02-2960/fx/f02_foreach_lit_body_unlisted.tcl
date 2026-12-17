proc h {} {foreach n {a b} {upvar 1 $n v; set v 1}}
proc p {} {
    h
    puts $c ;# TARGET
}
p
