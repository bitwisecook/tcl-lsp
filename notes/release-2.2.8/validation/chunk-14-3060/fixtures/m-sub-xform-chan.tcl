package require tcl::transform::core
oo::class create T {
    superclass ::tcl::transform::core
    method read {c d} { return $d }
}
T create ::t1
::t1 finalize ch
