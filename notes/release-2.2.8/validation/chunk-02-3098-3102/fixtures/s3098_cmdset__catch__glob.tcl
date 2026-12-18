package require tcltest
namespace import ::tcltest::*
proc Make {} {set c set; $c ::absent 1}
catch {Make}
puts $absent
