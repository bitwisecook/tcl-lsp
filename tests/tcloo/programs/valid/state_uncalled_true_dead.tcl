oo::class create C {method r {} {set k 0; if {$k} {puts never}; puts end}}
[C new] r
