interp create child
set status [catch {interp delete child; error late}]
puts [interp eval child {set x VALUE}]
