namespace eval nq {}
set ::nq::x {puts clean}
set nq::x [gets stdin]
eval $::nq::x
