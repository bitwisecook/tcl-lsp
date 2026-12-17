namespace eval a {proc h {} {return 1}}
rename ::a::h {}
proc c {} {::a::h}
c
