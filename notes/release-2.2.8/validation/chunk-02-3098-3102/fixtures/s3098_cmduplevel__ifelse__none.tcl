set ::c uplevel
proc Make {args} {$::c #0 {set absent 1}}
if {[llength $::argv] > 5} {set absent 0} else {Make}
puts $absent
