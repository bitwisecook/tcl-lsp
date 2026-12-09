proc p {} {
    source trace.tcl
    set f 0
    try {error boom} finally {set f 1}
}
catch {p} m
puts $m
