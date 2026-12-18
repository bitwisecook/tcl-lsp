proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
set a(k) CLEANCMD
set ::a(j) [gets stdin]
eval $a(k)
