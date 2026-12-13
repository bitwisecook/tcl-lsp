interp create child
proc Remove {} {set ignored [interp delete child]}
proc Read {} {puts [interp eval child {set x 1}]}
Read
