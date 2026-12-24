proc p {} {set l [list x;y]}
puts [catch p]
puts $errorInfo
puts [catch {set l [list x;y]}]
puts $errorInfo
puts [catch {eval {set l [list x;y]}}]
puts $errorInfo
set s {set l [list x;y]}
puts [catch $s]
puts $errorInfo
puts [catch {set k "a[list x;y]b"}]
puts $errorInfo
puts [catch {list [list x;y;list z] q}]
puts $errorInfo
set s nosuch
puts [expr {[catch $s]+1}]
puts $errorInfo
if {[catch $s]} {puts $errorInfo}
if {[catch $s m]} {puts $errorInfo}
while {[catch $s]} {puts $errorInfo;break}
proc p {} {global s errorInfo; puts [catch $s]; puts $errorInfo; puts [lindex [catch $s] 0]; puts $errorInfo; if {[catch $s]} {puts $errorInfo}; puts [list a [catch $s;list b]];puts $errorInfo}
p
eval {puts [catch $s];puts $errorInfo}
foreach x {1} {puts [catch $s];puts $errorInfo}
namespace eval q {puts [catch $::s];puts $::errorInfo}
puts [catch {catch $s;list [catch $s]}]
puts $errorInfo
