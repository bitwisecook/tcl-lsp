proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
proc helper {} {return 1} ;# D:d1
rename helper {}
proc helper {} {return 2} ;# D:d2
