package require tcl::chan::events
oo::class create H {
    superclass ::tcl::chan::events
    variable cnt
    method bump {} { incr cnt }
}
set h [H new]
$h bump
