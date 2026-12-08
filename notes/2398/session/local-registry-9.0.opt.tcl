namespace eval ::mathop {proc + args {return SHADOW}}
namespace eval ::tcl {proc proof {} {set v SHADOW; return $v}}
puts [::tcl::proof]


# -------------
# optimised: 1 rewrite(s)
# O103  Fold pure-proc call to '::mathop::+' to its constant return
