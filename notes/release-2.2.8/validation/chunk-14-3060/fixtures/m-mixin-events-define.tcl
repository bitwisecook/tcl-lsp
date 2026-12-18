package require tcl::chan::events
oo::class create H
oo::define H mixin ::tcl::chan::events
[H new] allow read
