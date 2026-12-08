load {} Pkga
set status [catch {pkga_calc add -3000000000 0} message options]
puts [list $status $message [dict get $options -errorcode]]
