puts [switch -glob -- ab {a* {interp create child}}; interp eval child {set x 1}]
