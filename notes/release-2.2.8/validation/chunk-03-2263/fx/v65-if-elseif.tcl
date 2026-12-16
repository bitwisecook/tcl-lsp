proc p {} { set x 1; if {0} { } elseif {[unset x] eq ""} { }; puts [catch {set x}] }
p
