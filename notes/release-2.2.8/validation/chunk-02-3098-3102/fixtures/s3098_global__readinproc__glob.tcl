package require tcltest
namespace import ::tcltest::*
proc Make {} {global absent; set absent 1}
Make
proc show {} {puts $::absent}
show
