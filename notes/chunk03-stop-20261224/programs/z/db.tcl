proc h {b} {uplevel 1 $b}
proc p {} {
    h {puts $zz; set q [expr $zz + 1]}
}
p
