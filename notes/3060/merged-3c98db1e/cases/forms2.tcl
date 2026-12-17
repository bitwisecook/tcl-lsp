package require tcl::chan::core
package require tcl::chan::events
package require tcl::transform::core
oo::class create Handler {superclass ::tcl::chan::events}
set core [::tcl::chan::core create ::AuditCore]
set events [::tcl::chan::events create ::AuditEvents]
set transform [::tcl::transform::core create ::AuditTransform]
set made [list [::tcl::chan::core new] [tcl::chan::events new] [::tcl::transform::core new]]
set handler [Handler create ::AuditHandler]
puts [list [info object class $core] [info object class $events] \
    [info object class $transform] $made [info object class $handler]]
