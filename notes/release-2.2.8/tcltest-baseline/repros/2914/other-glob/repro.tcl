package require tcltest
namespace eval ::foo {proc bar {} {}}; namespace import ::foo::*
proc Make {args} {return obj}
set q [Make new]
puts $absent
