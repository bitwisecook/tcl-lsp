proc rebind {} {rename ::set ::stockset; proc ::set args {return NEW}}
proc p {} {list [catch {rebind; set q ORIGINAL} m] $m}
puts [p]
