proc h {} {return 1}
h
rename h {}
proc h {} {return 2}
h
