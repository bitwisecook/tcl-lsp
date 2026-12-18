proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
proc t {args} {set ::x [gets stdin]}
set x CLEANCMD
trace add variable y write t
set y 1
eval $x
