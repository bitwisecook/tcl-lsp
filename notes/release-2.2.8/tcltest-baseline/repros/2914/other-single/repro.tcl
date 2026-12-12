package require tcltest
namespace eval ::foo {namespace export bar; proc bar {} {}}; namespace import ::foo::bar
proc Make {args} {return obj}
set q [Make new]
puts $absent
