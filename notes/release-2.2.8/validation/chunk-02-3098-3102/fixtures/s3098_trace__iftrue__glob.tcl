package require tcltest
namespace import ::tcltest::*
proc Lazy {a b c} {set ::absent 1}
proc Make {} {trace add variable ::absent read Lazy}
if {1} {Make}
puts $absent
