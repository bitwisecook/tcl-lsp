namespace eval ns {}
namespace upvar ns nv v
puts [list [set ns::nv 1] $v]
