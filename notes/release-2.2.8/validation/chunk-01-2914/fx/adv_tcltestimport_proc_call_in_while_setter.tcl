package require tcltest
namespace import ::tcltest::*
proc Make {args} {global absent; set absent 1}
set i 0
while {$i < 1} {Make new; incr i}
puts $absent
