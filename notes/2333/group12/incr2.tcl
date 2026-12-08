proc show {rc r} { puts [list $rc $r $::errorCode]; puts "  [string map [list \n { | }] $::errorInfo]" }
catch {unset n}
set rc [catch {incr n abc} r]; show $rc $r
set z abc
set rc [catch {incr n $z} r]; show $rc $r
set n x
set rc [catch {incr n abc} r]; show $rc $r
set rc [catch {incr n 1} r]; show $rc $r
catch {unset n}
set c incr
set rc [catch {$c n abc} r]; show $rc $r
set rc [catch {$c n} r]; show $rc $r
proc p {} { incr n abc }
set rc [catch {p} r]; show $rc $r
proc q {z} { incr n $z }
set rc [catch {q abc} r]; show $rc $r
proc s {} { set n x; incr n abc }
set rc [catch {s} r]; show $rc $r
set rc [catch {incr ::nope 2.5} r]; show $rc $r
