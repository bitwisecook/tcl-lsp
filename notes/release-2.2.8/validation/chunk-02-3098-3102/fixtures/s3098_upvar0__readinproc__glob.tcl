package require tcltest
namespace import ::tcltest::*
proc Make {} {upvar #0 absent a; set a 1}
Make
proc show {} {puts $::absent}
show
