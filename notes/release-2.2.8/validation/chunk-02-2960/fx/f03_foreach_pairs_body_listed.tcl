proc h {} {foreach {n m} {a 1 b 2} {upvar 1 $n v; set v $m}}
proc p {} {
    h
    puts $b ;# TARGET
}
p
