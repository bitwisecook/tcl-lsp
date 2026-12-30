if {[info commands ::tcl::string::length] eq ""} exit
rename ::tcl::string::length ::old
puts [catch {string length abc} m]\ $m
proc ::tcl::string::length args {return mine$args}
puts [catch {string length abc} m]\ $m
proc q {} {string length zz}
puts [q]
