package require tcl::chan::events
oo::class create H {
    superclass ::tcl::chan::events
    method finalize {c} { next $c }
}
set h [H new]
$h finalize ch
