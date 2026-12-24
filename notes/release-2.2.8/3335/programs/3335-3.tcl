set g 3
namespace eval n {variable v $::g}
set g 4
puts $g$n::v
