set flag [expr {[info exists ::env(FLAG)]}]
proc change {} {rename if saved; proc if {a b} {puts "<$a|$b>"}}
proc go {} {if {$::flag} {proc change {} {}}}
go
change
if {1   +  1} {puts    hello}
