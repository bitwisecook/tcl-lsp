proc h {l} {foreach n $l {upvar 1 $n v; set v 1; unset v}}
proc p {} {
    h {a b}
    puts $a ;# TARGET
}
p
