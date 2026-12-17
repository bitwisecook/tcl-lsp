proc p {} {
namespace eval ns {}
namespace upvar ns nv v
puts [list $v [set ns::nv 1]]
}
p
