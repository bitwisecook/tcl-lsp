proc bump {n} {upvar 1 $n v; incr v}
namespace eval ns {variable g 1}
proc c {} {bump ::ns::g}
c
puts $::ns::g
