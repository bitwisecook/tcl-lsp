interp create child
puts [catch {eval {error stop;} {interp delete child}}; interp eval child {set x 1}]
