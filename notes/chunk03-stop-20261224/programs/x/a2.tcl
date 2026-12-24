proc p {} {global a b c; set a x; set b y; set c z}
puts [p]
proc q {} {catch {set a x; set b y; set c z} m; return $m$a$b$c}
puts [q]
proc r {} {upvar 0 ::a a ::b b ::c c; set a x; set b y; set c z}
puts [r]
proc s {} {global a b c; if {[llength [info commands puts]]} {set a x; set b y; set c w}}
puts [s]
