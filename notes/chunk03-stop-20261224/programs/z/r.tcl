proc h {b} {uplevel 1 $b}
proc p {c} {
    set x 3
    if {$c} {h {puts $x}} else {puts no}
    h {set x 4}
    puts $x
}
p 1; p 0
