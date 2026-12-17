proc h {l} {foreach n $l {uplevel 1 [list set $n 1]}}
proc p {} {
    h {a}
    puts $b ;# TARGET
}
p
