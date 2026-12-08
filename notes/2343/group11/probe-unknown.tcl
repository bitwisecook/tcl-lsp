puts [list unknown [llength [info commands ::unknown]] [llength [info procs ::unknown]]]
set rc [catch {nosuch} m o]
puts [list $rc $m [dict get $o -errorcode] $::errorCode]
