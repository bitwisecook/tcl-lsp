package require tcltest
namespace import ::tcltest::*
set ::c uplevel
proc Make {} {$::c 1 {set absent 1}}
Make
proc show {} {puts $::absent}
show
