proc p {} { set x 1; catch {unset x}; puts $x }
p
