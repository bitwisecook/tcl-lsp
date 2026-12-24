set g 1
proc p {} {set ::g 2}
if {[catch {p} r]} {puts bad}
puts $g
