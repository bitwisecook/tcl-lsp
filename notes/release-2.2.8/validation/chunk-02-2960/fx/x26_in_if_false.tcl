proc h {l x} {foreach n $l {upvar 1 $n v; set v $x}}
proc p {} {
    set c 0
    if {$c} {h {a b} 1}
    puts $a ;# TARGET
}
p
