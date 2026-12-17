package require tcltest
namespace import ::tcltest::*
namespace eval n {proc Make {} {namespace upvar :: absent a; set a 1}}
n::Make
puts $absent
