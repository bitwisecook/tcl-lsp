package require tcl::chan::events
oo::class create H {superclass ::tcl::chan::events}
oo::define H method watch {c m} { next $c $m }
[H new] watch ch read
