package require tcltest
namespace import ::tcltest::*
proc Make {args} {return obj}
catch {Make new}
puts $absent
