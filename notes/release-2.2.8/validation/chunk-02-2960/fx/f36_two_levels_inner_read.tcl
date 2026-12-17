proc h {l} {foreach n $l {upvar 1 $n v; set v 1}}
proc q {} {
    h {a}
    puts $a ;# TARGET
}
q
