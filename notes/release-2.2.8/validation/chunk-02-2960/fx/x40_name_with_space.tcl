proc h {l x} {foreach n $l {upvar 1 $n v; set v $x}}
proc p {} {
    h {{a b}} 1
    puts ${a b} ;# TARGET
}
p
