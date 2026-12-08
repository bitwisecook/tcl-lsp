puts [list outer [info script]]
set rc [catch {source /tmp/tcl-since-225/2330/outer-default.tcl} value]
puts [list after [info script] $rc $value]
