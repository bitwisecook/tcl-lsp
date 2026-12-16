# custom handler that itself raises an error; then a later event still delivered
set log {}
proc h {msg opts} { lappend ::log [list h $msg]; error "handler-boom" }
puts [list set [catch {interp bgerror {} h} r] $r]
after 0 {error first}
after 0 {lappend ::log second-ok}
update
puts [list log $log]
puts [list after-handler [interp bgerror {}]]
