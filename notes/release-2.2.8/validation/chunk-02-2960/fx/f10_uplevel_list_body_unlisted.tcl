proc h {} {foreach n {a b} {uplevel 1 [list set $n 1]}}
proc p {} {
    h
    puts $c ;# TARGET
}
p
