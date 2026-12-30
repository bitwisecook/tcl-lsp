puts [catch {proc tcl::mathfunc::hid {} {}} m]:$m
foreach n {mathfunc mathop dict} {puts [namespace exists ::tcl::$n]}
