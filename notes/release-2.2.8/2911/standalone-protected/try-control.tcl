if 1 {interp create child}; try {error early; interp delete child} on error {} {}; puts [interp eval child {set x 1}]
