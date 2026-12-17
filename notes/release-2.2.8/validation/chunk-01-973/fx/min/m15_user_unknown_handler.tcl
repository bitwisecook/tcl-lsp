proc unknown {args} {return handled}
proc h {} {return 1}
rename h {}
h
