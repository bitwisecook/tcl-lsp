package require tcltest
namespace import ::tcltest::*
proc Make {} {eval "set ::absent 1"}
catch {Make}
puts $absent
