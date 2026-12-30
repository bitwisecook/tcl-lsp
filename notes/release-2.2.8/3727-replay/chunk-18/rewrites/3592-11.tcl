set flag [expr {[info exists ::env(FLAG)]}]
proc change {} {}
if {$flag} {proc change {} {rename while saved; proc while {a b} {puts "<$a|$b>"}}}
change
while {0   >  1} {puts    hello}
