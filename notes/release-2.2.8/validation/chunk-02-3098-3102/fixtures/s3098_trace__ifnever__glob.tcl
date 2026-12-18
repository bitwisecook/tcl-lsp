package require tcltest
namespace import ::tcltest::*
proc Lazy {a b c} {set ::absent 1}
proc Make {} {trace add variable ::absent read Lazy}
if {[llength $::argv] > 5} {Make}
puts $absent
