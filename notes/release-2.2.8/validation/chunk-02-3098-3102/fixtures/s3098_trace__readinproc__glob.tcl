package require tcltest
namespace import ::tcltest::*
proc Lazy {a b c} {set ::absent 1}
proc Make {} {trace add variable ::absent read Lazy}
Make
proc show {} {puts $::absent}
show
