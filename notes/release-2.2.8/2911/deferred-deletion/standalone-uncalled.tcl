interp create child; proc Reset {} {interp delete child; interp create child}; puts [interp eval child {set x 1}]
