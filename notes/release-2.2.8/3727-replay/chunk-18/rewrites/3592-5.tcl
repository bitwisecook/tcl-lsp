set flag [expr {[info exists ::env(FLAG)]}]
proc change {} {rename if saved; proc if {a b} {puts "<$a|$b>"}}
proc h {} {}
if {$flag} {interp alias {} change {} h}
change
if {1   +  1} {puts    hello}
