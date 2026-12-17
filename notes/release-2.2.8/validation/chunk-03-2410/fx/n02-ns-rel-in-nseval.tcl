proc bump {n} {upvar 1 $n v; incr v}
namespace eval ns {variable g 1}
namespace eval ns {bump g; puts $g}
puts $::ns::g
