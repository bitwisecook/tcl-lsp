package require tcltest
namespace import ::tcltest::*
proc Make {} {uplevel #0 {set absent 1}}
Make
proc show {} {puts $::absent}
show
