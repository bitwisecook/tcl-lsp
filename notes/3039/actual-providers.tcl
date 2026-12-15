package require tcl::chan::core
package require tcl::chan::events
package require tcl::transform::core
package require fileutil::magic::filetype
oo::class create ChannelBase {superclass ::tcl::chan::core}
oo::class create ChannelEvents {superclass ::tcl::chan::events}
oo::class create TransformBase {superclass ::tcl::transform::core}
puts [expr {[fileutil::magic::filetype [info script]] ne ""}]
