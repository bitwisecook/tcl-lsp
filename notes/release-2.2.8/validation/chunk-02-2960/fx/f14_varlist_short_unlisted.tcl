proc h {l} {foreach n $l {upvar 1 $n v; set v 1}}
proc p {} {
    set names {a}
    h $names
    puts $b ;# TARGET
}
p
