set flag [expr {[info exists ::env(FLAG)]}]
if {!$flag} {proc change {} {rename if saved; proc if {a b} {puts "<$a|$b>"}}} else {proc change {} {}}
change
if {1   +  1} {puts    hello}
