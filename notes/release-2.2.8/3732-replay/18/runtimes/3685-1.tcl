namespace eval ns {variable w 5}
proc p {} {global ns::w; puts $w}
p
proc q {} {global ::ns::w; puts $w; set w 6; puts [info locals][info vars]}
q
puts $ns::w
namespace eval ns {proc r {} {global ns::w; puts $w}}
ns::r
