proc Make {} {set cmd {set ::absent 1}; {*}$cmd}
if {[llength $::argv] > 5} {set absent 0} else {Make}
puts $absent
