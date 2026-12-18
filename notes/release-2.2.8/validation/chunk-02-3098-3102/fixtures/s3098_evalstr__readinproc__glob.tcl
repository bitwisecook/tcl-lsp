package require tcltest
namespace import ::tcltest::*
proc Make {} {eval "set ::absent 1"}
Make
proc show {} {puts $::absent}
show
