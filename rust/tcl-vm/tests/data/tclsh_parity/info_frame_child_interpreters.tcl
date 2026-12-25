# `info frame` and error traces through aliases into another interpreter (#3008).
# A script read from standard input has no file to place its commands in.
if {[info script] eq "" || [catch {info frame}]} {puts skipped; exit}
proc wr {} {set n [info frame]; for {set i 1} {$i<=$n} {incr i} {set d [info frame $i]; catch {dict set d file [file tail [dict get $d file]]}; puts "$i $d"}}
interp create k
k alias pw wr
interp alias {} al {} wr

catch {wr}
puts --
catch {al}
puts --
catch {k eval {}; wr}
puts --
catch {k eval {}} m
puts --
catch {k eval pw}
puts --
if 1 {k eval pw}
puts --
interp create k
proc wr {} {error x}
k alias pw wr
catch {k eval pw}; puts $errorInfo
catch {k eval {pw a}}; puts $errorInfo
catch {k eval {set a [pw]}}; puts $errorInfo
k alias pi incr zork x
catch {k eval pi}; puts $errorInfo
catch {k eval {catch pi; set errorInfo}} m; puts $m
