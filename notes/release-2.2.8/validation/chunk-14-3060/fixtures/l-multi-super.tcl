package require tcl::chan::events
package require tcl::transform::core
oo::class create A {superclass ::tcl::chan::events ::tcl::transform::core}
A create ::a
