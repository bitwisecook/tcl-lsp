proc h {l} {foreach n $l {upvar 1 $n v; set v 1}}
proc p {} {
    h {{a b}}
    puts ${a b} ;# TARGET
}
p
