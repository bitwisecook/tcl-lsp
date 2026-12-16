proc p {} { set a(k) 1; if {[unset a(k)] eq ""} { puts [catch {set a(k)} m]; puts $m } }
p
