proc p {} {
    set a(k) 1
    array set a {j 1}
    if {[info exists a(j)]} {puts yes} else {puts no}
}
p
