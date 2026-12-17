proc bump {n} {upvar 1 $n v; incr v}
namespace eval ns {variable g 1}
namespace eval other {bump ns::g}
puts $::ns::g
