proc h {} {return 1}
namespace eval a {proc h {} {return 2}}
rename ::h {}
h
