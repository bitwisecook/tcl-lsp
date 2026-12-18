proc p {} {
namespace eval ns {}
namespace upvar ns nv v
puts [list [set v 1] $ns::nv]
}
p
