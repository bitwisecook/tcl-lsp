set auditFile [lindex $argv 0]
set argv {}
set argc 0
set auditStatus [catch {source $auditFile} auditResult]
puts [list $auditStatus $auditResult]
