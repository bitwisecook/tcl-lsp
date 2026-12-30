set flag [expr {[info exists ::env(FLAG)]}]
proc change {} {rename eval saved; proc eval args {puts <$args>}}
if {$flag} {proc change {} {}}
change
eval {puts    hello}
