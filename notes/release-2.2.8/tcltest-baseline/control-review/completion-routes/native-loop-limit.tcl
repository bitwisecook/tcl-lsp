interp create child
interp limit child command -value 100
set status [catch {child eval {while {1} {continue}; set reached 1}} message options]
interp limit child command -value {}
puts [list $status $message [dict get $options -errorcode] [child eval {info exists reached}]]
