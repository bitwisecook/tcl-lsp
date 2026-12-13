interp create child; proc Reset {} {set ignored [interp delete child]; interp create child}; puts [interp eval child {set x 1}]
