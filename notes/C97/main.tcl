proc scriptName {} {info script}
puts [list file [info script] [scriptName]]
puts [list set [info script context.tcl] [info script]]
puts [list sub [source child.tcl] [info script]]
puts [list fail [catch {source bad.tcl} result] $result [info script]]
puts [list surplus [catch {info script one two} result] $result [info script]]
