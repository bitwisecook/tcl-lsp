set rc [catch {source -encoding cp1252 cp1252.tcl} message]
puts [list $rc $message]
if {$rc} {puts $::errorCode}
