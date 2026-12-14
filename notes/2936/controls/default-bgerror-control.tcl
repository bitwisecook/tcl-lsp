set events {}
proc bgerror {message} {lappend ::events [list default $message]}
proc record {message options} {
    set codeIndex [lsearch -exact $options -code]
    lappend ::events [list custom $message [lindex $options [expr {$codeIndex + 1}]]]
}
set code [catch {interp bgerror {}} handler]
puts [list default-query $code $handler]
after 0 {error first}
update
puts [list default-delivery $events]
if {!$code} {
    puts [list custom-query [interp bgerror {} record]]
    after 0 {error second}
    update
    puts [list custom-delivery $events]
}
