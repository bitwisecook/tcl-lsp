puts [catch {proc tcl::mathfunc::hid {} {}} m]:$m; puts [catch {proc nope::hid {} {}} m]:$m; puts [namespace children ::tcl]
