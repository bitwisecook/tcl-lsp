# multi-word command prefix and namespace-qualified handler; reset to default
namespace eval ns { proc h {tag msg opts} { lappend ::log [list $tag $msg] } }
set log {}
interp bgerror {} {ns::h TAG}
after 0 {error x}
update
puts [list q [interp bgerror {}] $log]
proc bgerror m { lappend ::log [list legacy $m] }
interp bgerror {} ::tcl::Bgerror
after 0 {error y}
update
puts [list q [interp bgerror {}] $log]
