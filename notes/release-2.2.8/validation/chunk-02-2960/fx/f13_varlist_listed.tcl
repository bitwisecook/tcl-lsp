proc h {l} {foreach n $l {upvar 1 $n v; set v 1}}
proc p {} {
    set names {a b}
    h $names
    puts $a ;# TARGET
}
p
