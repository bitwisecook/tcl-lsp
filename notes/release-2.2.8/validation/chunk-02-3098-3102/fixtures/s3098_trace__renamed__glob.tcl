package require tcltest
namespace import ::tcltest::*
proc Lazy {a b c} {set ::absent 1}
proc Make {} {trace add variable ::absent read Lazy}
rename Make Make2
Make2
puts $absent
