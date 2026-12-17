proc h {l x} {foreach n $l {upvar 1 $n v; set v $x}}
proc p {} {
    set names {a b}
    h $names 1
    puts $a ;# TARGET
}
p
