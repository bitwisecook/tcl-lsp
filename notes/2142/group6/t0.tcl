proc p {} {
    source [file join [file dirname [info script]] trace.tcl]
    set f 0
    try {error boom} finally {set f 1}
}
catch {p} m
puts $m
