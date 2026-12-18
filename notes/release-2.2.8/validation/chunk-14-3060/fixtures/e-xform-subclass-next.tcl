package require tcl::transform::core
oo::class create H {
    superclass ::tcl::transform::core
    method finalize {c} { next $c }
}
set h [H new]
$h finalize ch
