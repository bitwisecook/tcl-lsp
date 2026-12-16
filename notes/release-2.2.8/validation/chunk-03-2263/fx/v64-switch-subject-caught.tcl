proc p {} { set x 1; switch -- [unset x] { default { puts [catch {set x}] } } }
p
