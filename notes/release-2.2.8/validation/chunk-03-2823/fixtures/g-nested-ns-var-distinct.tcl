proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
namespace eval a {variable v CLEANCMD}
namespace eval b {variable v CLEANCMD}
set ::b::v [gets stdin]
eval $::a::v
