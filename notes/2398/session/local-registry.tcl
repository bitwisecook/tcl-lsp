namespace eval ::mathop {proc + args {return SHADOW}}
namespace eval ::tcl {proc proof {} {set v [mathop::+ 40 2]; return $v}}
puts [::tcl::proof]
