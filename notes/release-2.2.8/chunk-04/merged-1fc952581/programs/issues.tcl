### i3354
proc f {} {set {my var} 1; append {my var} 2; puts ${my var}}
f
### i3354l
proc f {} {set {my var} 1; lappend {my var} 3; puts ${my var}}
f
### i3354q
proc f {} {set {a"b} 1; append {a"b} 2; puts ${a"b}}
f
### i3361
proc f {p} {if {$p <= 0} {return $b}; set b 5; puts x}
puts [catch {f 0} m]:$m
### i3444
proc p {} {set long 1; switch a "a {puts \[set long\]}"}
p
### i3444e
proc p {} {set long 1; switch -exact -- a "a - b {puts \[set long\]} default {puts \[set long\]}"}
p
### i3480
proc p {} {foreach e {a\x20b} {puts [string length $e]}}
p
### i3480r
proc p {} {puts [regexp {^\x61b$} ab]; switch -regexp ab {{^\x61b$} {puts y} default {puts n}}}
p
