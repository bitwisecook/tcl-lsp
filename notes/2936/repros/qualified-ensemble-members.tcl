puts [list [info commands ::tcl::array::for] [info commands ::tcl::string::insert]]
array set a {key value}
set result [catch {::tcl::array::for {k v} a {set seen [list $k $v]}} message]
puts [list $result $message]
set result [catch {::tcl::string::insert abc 1 X} message]
puts [list $result $message]
if {[info exists seen]} {puts $seen}
