package require tcltest
namespace import ::tcltest::*
proc Make {} {apply {{} {set ::absent 1}}}
Make
proc show {} {puts $::absent}
show
