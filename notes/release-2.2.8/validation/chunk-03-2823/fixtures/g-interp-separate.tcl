proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
interp create ii
ii eval {set x [gets stdin]}
set x CLEANCMD
eval $x
