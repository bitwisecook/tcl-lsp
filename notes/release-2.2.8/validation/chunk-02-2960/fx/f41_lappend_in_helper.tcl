proc h {l} {foreach n $l {upvar 1 $n v; lappend v 1}}
proc p {} {
    h {a b}
    puts $b ;# TARGET
}
p
