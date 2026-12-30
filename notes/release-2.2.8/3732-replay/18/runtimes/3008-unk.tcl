namespace eval ns {}
proc ::unknown args {puts "global:$args [info level]"; puts [info level 0]}
proc ns::unknown args {puts "ns:$args"}
namespace eval ns {nosuch 1}
proc ns::p {} {nosuch 2}
ns::p
proc ::unknown args {error bad}
catch {nosuch 3}; puts $::errorInfo
