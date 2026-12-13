interp create child
set status [catch {error early; interp delete child}]
puts [interp eval child {set x VALUE}]
