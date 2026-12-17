package require tcltest
namespace import ::tcltest::*
if {[info exists env(HOME)]} {proc Make {args} {return obj}}
Make new
puts $absent
