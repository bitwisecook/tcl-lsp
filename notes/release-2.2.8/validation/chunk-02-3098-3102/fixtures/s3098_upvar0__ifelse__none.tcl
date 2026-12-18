proc Make {} {upvar #0 absent a; set a 1}
if {[llength $::argv] > 5} {set absent 0} else {Make}
puts $absent
