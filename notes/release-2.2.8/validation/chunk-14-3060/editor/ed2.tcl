package require tcl::chan::core
set c [::tcl::chan::core new]
$c initialize ch read
oo::class create U {
    method hi {} {}
}
set u [U new]
$u hi
