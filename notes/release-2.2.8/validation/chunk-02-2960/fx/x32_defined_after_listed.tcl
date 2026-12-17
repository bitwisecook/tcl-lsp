proc p {} {
    h {a b} 1
    puts $a ;# TARGET
}
proc h {l x} {foreach n $l {upvar 1 $n v; set v $x}}
p
