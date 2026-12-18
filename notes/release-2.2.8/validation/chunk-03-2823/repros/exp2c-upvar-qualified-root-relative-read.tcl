namespace eval nq {}
set ::nq::x {puts clean}
upvar 0 ::nq::x y
set y [gets stdin]
eval $nq::x
