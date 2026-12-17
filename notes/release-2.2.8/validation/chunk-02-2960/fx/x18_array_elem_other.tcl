proc h {l x} {foreach n $l {upvar 1 $n v; set v $x}}
proc p {} {
    h {a(x)} 1
    puts $a(y) ;# TARGET
}
p
