puts [catch {proc tcl::mathfunc::hid {} {}} m]:$m
puts [namespace exists ::tcl::mathfunc]:[namespace exists ::tcl::mathop]:[namespace exists ::tcl::dict]
