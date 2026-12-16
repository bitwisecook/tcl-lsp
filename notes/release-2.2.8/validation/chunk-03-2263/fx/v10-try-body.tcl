proc p {} { set x 1; try { unset x } finally { puts fin }; puts $x }
p
