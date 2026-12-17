proc h {l} {foreach n $l {upvar 1 $n v; set v 1}; if {[incr ::depth] < 2} {h $l}}
proc p {} {
    h {a b}
    puts $c ;# TARGET
}
p
