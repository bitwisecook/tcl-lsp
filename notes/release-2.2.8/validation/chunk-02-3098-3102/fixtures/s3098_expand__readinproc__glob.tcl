package require tcltest
namespace import ::tcltest::*
proc Make {} {set cmd {set ::absent 1}; {*}$cmd}
Make
proc show {} {puts $::absent}
show
