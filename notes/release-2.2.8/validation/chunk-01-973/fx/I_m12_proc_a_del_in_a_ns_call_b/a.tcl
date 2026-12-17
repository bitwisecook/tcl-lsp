proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
namespace eval n {proc helper {} {return 1}} ;# D:d1
rename ::n::helper {}
