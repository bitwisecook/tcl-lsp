package require tcltest
namespace import ::tcltest::*
proc Make {} {}
Make
proc show {} {puts $::absent}
show
