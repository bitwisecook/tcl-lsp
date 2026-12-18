package require tcltest
namespace import ::tcltest::*
interp alias {} Make {} set ::absent 1
Make
proc show {} {puts $::absent}
show
