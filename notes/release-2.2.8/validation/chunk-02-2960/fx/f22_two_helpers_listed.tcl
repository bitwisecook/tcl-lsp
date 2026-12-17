proc h1 {l} {foreach n $l {upvar 1 $n v; set v 1}}
proc h2 {l} {foreach n $l {upvar 1 $n v; set v 1}}
proc p {} {
    h1 {a}
    h2 {b}
    puts $b ;# TARGET
}
p
