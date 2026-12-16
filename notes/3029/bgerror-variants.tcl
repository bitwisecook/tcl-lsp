proc bgerror {message} {lappend ::events [list default $message $::errorCode]}
proc capture {tag message options} {
    lappend ::events [list $tag $message [dict get $options -code] [dict get $options -errorcode]]
}
set events {}
after idle {error {first $value} {} FIRST}
namespace eval runner {update idletasks}
puts [list legacy $events]
if {[package vcompare [info patchlevel] 8.5] >= 0} {
    puts [list invalid [catch {interp bgerror {} {}} result options] $result [dict get $options -errorcode]]
    interp bgerror {} [list capture {tag with spaces}]
    after 0 {error {second [value]} {} SECOND}
    proc drain {} {update}
    drain
    puts [list configured $events]
    interp create child
    interp eval child {
        proc record {message options} {
            set ::capture [list $message [dict get $options -errorcode]]
        }
    }
    puts [list parent [interp bgerror {}] child [interp bgerror child]]
    interp bgerror child record
    child eval {after 0 {error {child only} {} CHILD}; update}
    puts [list child [child eval {set capture}] parent $events]
}
