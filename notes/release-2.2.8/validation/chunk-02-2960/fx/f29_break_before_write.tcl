proc h {l} {foreach n $l {break; upvar 1 $n v; set v 1}}
proc p {} {
    h {a b}
    puts $a ;# TARGET
}
p
