package require tcltest
namespace import ::tcltest::*
proc Make {} {uplevel 1 [list set absent 1]}
Make
proc show {} {puts $::absent}
show
