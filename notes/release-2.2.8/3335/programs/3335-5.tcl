set g 3
namespace eval n {proc q {} {puts $::g}; q}
set g 4
puts $g
