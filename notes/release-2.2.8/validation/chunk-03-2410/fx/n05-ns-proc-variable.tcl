proc bump {n} {upvar 1 $n v; incr v}
namespace eval ns {variable g 1; proc c {} {variable g; bump g}}
ns::c
puts $::ns::g
