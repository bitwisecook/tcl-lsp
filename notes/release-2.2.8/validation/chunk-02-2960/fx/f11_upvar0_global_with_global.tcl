proc h {} {foreach n {g1 g2} {upvar #0 $n v; set v 1}}
proc p {} {
    h
    global g1
    puts $g1 ;# TARGET
}
p
