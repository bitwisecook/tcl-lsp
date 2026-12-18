proc Make {} {set v absent; eval set ::$v 1}
if {[llength $::argv] > 5} {set absent 0} else {Make}
puts $absent
