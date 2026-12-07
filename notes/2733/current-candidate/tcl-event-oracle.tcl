proc when {event script} {set ::test_events($event) $script}
proc call {name args} {uplevel #0 [list $name {*}$args]}
source [lindex $argv 0]
set init [catch $::test_events(RULE_INIT) init_message]
puts [list init $init $init_message]
set status [catch $::test_events(CLIENT_DATA) result options]
puts [list event $status [dict get $options -errorcode]]
