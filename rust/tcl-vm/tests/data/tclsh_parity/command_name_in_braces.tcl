# a command whose name holds substitution characters, written in braces
set a 7
proc {foo$a} {args} {return "ok $args"}
proc {x[y]} {args} {return "ok2 $args"}
{foo$a} 1
puts [{foo$a} 1]
puts [{x[y]} 1]
proc p {} {set a 7; {foo$a} 2}
puts [p]
proc q {} {{x[y]} 2}
puts [q]
puts ["foo\$a" 3]
puts [foo\$a 3]
eval [list {foo$a} 4]
puts [eval [list {foo$a} 4]]
proc {b\n} {} {return bs}
puts [{b\n}]; {b\n}; eval [list {b\n}]
puts [catch {{foo$a} 5} m]$m
puts [catch {puts [{foo$a} 5]} m]$m
puts [if 1 {{foo$a} 9}]
proc r {} {
    set l {}
    foreach x {1 2} {lappend l [{foo$a} $x]}
    catch {{foo$a} 6} m
    list $l $m "[{x[y]} 8]"
}
puts [r]
puts [catch {{no$a} 1} m]$m
puts $::errorInfo
