namespace eval a {proc h {} {return 1}}
namespace delete a
::a::h
