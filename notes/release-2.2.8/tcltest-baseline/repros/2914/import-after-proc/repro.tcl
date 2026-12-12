package require tcltest
proc Make {args} {return obj}
namespace eval ::foo {proc bar {} {}}; namespace import ::foo::*
set q [Make new]
puts $absent
