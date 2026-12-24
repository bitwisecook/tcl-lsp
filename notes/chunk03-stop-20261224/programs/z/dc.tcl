proc h {} {uplevel 1 {puts $zz; set q [expr $zz + 1]}}
proc p {} {
    h
}
p
