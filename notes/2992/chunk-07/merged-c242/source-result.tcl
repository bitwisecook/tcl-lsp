set code [catch {source [lindex $argv 0]} result]
puts [list source-result $code $result]
if {$code != 0} {exit 1}
