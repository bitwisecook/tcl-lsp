set flag [expr {[info exists ::env(FLAG)]}]
proc change {} {rename while saved; proc while {a b} {puts "<$a|$b>"}}
if {$flag} {proc change {} {}}
change
while {0   >  1} {puts    hello}
