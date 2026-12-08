set c lreplace
set rc [catch {$c {a b c} 5 6 x} m]
puts [expr {$rc ? "$rc:$m:$::errorCode" : "$rc:$m"}]
