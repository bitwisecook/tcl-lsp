set v x
set rc [catch {incr v abc} m]
puts "$rc:$m:[string trim [lindex [split $::errorInfo \n] 1]]"
set c incr
set v x
set rc [catch {$c v abc} m]
puts "$rc:$m:[string trim [lindex [split $::errorInfo \n] 1]]"
catch {unset u}
set rc [catch {incr u abc} m]
puts "$rc:$m:[string trim [lindex [split $::errorInfo \n] 1]]"
