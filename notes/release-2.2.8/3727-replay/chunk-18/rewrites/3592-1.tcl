set flag [expr {[info exists ::env(FLAG)]}]
proc change {} {rename if saved; proc if {a b} {puts "<$a|$b>"}}
if {$flag} {proc change {} {}}
change
if {1   +  1} {puts    hello}
