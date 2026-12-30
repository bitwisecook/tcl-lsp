set flag [expr {[info exists ::env(FLAG)]}]
proc change {} {rename expr saved; proc expr args {puts <$args>}}
if {$flag} {proc change {} {}}
change
expr {1   +  1}
