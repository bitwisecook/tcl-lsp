if 1 {interp create child}; try {interp delete child; error later} on error {} {}; puts [interp eval child {set x 1}]
