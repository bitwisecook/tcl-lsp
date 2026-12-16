set status [catch {source [lindex $argv 0]} result]
puts [list source-result $status $result]
exit $status
