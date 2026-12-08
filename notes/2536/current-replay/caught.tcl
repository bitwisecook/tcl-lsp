puts [info exists ::errorCode]/[info exists ::errorInfo]
if {[info exists ::errorInfo]} {puts [string range $::errorInfo 0 80]}
if {[info exists ::errorCode]} {puts $::errorCode}
set rc [catch {error boom {real trace} {APP REAL}} message]
puts [list $rc $message $::errorInfo $::errorCode]
