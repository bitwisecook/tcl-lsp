proc h {l f} {foreach n $l {if {$f} {upvar 1 $n v; set v 1}}}
proc p {} {
    h {a b} 0
    puts $a ;# TARGET
}
p
