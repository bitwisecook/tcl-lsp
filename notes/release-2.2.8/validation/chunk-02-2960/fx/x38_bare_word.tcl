proc h {l x} {foreach n $l {upvar 1 $n v; set v $x}}
proc p {} {
    h a 1
    puts $a ;# TARGET
}
p
