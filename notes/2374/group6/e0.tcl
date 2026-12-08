proc p {} {
    set a(k) 1
    if {[info exists a(k)]} { puts $a(j) }
}
catch {p} m; puts $m
