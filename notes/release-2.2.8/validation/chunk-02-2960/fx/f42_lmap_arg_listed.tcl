proc h {l} {lmap n $l {upvar 1 $n v; set v 1}}
proc p {} {
    h {a}
    puts $a ;# TARGET
}
p
