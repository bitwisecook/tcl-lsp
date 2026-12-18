package require tcl::chan::core
oo::class create H {
    superclass ::tcl::chan::core
    method finalize {c} { next $c }
}
set h [H new]
$h finalize ch
