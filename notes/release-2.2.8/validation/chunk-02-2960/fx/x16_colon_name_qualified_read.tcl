proc h {l x} {foreach n $l {upvar 1 $n v; set v $x}}
proc p {} {
    h {::gx} 1
    puts $::gx ;# TARGET
}
p
