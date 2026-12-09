proc p {} {
    array set a {j 1}
    set a(k) 1
    if {[info exists a(j)]} {puts yes} else {puts no}
}
p
