proc bump {n} {upvar 1 $n v; incr v}
namespace eval ns {proc c {} {bump ::g}}
set g 1
ns::c
puts $g
