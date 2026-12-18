rename proc ::saved
interp alias {} [string trim { proc }] {} ::saved
proc Make {args} {uplevel 1 {set absent 1}}
if {[llength $::argv] > 5} {set absent 0} else {Make}
puts $absent
