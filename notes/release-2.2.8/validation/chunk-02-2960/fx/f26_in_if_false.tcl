proc h {l} {foreach n $l {upvar 1 $n v; set v 1}}
proc p {} {
    set c 0
    if {$c} {h {a b}}
    puts $a ;# TARGET
}
p
