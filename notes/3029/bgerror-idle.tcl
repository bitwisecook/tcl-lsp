set events {}
proc bgerror {message} {lappend ::events [list default $message]}
after 0 {error first}
after 0 {lappend ::events timer}
after idle {lappend ::events idle}
update
puts $events
