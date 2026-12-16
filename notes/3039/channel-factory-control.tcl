package require tcl::chan::core
package require tcl::chan::events
package require tcl::transform::core

set core [::tcl::chan::core create ::AuditCore]
set events [::tcl::chan::events create ::AuditEvents]
set transform [::tcl::transform::core create ::AuditTransform]
puts [list [info object class $core] [info object class $events] [info object class $transform]]
