proc h {l x} {foreach n $l {upvar 1 $n v; set v $x}}
proc p {} {
    set names {a}
    h $names 1
    puts $b ;# TARGET
}
p
