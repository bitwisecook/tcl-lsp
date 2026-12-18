package require tcltest
namespace import ::tcltest::*
proc Make {} {}
catch {Make}
puts $absent
