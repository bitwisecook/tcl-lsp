proc h {} {lmap n {a b} {upvar 1 $n v; set v 1}}
proc p {} {
    h
    puts $a ;# TARGET
}
p
