proc h {l} {foreach {n m} $l {upvar 1 $n v; set v $m}}
proc p {} {
    h {a 1}
    puts $b ;# TARGET
}
p
