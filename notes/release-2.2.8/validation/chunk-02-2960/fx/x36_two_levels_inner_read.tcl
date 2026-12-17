proc h {l x} {foreach n $l {upvar 1 $n v; set v $x}}
proc q {} {
    h {a} 1
    puts $a ;# TARGET
}
q
