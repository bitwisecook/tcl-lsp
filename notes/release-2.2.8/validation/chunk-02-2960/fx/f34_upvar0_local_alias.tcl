proc h {l} {foreach n $l {upvar 0 $n v; set v 1}}
proc p {} {
    h {a}
    puts $a ;# TARGET
}
p
