proc Make {} {set c set; $c ::absent 1}
if {[llength $::argv] > 5} {set absent 0} else {Make}
puts $absent
