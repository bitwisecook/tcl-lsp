proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
global a b c
set b [gets stdin]
set ::a CLEANCMD
eval $::a
