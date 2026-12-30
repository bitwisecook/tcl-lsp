foreach s {{clock format 0 -gmt 1} {clock scan "1 Jan 2000" -gmt 1} {clock add 0 1 day} {clock format 1e9 -gmt 1} {clock format 86400 -format "%Y-%m-%d %H:%M" -gmt 1} {clock scan 2001-02-03 -format %Y-%m-%d -gmt 1} {clock add 0 3 months -gmt 1} {clock foo} {clock format} {clock} {expr {[clock seconds]>1e9}} {expr {[clock clicks]!=0}} {expr {min(3,1,2)}} {expr {max(3,1,2)}} {expr {max()}} {expr {min(a)}} {expr {min(1,2.0)}} {info commands ::clock} {info procs ::clock} {namespace ensemble exists clock} {clock scan now -base 0 -gmt 1} {clock format 0 -format %Z -timezone :UTC} {clock format 0 -locale de -format %A -gmt 1} {info commands tcl::mathfunc::m*} {auto_execok nosuchx} {info exists ::auto_path} {lsort [info loaded]}} {puts [list $s [catch $s m] $m]}
proc clock args {return mine:$args}
puts [clock format 0]
rename clock {}
puts [catch {clock seconds} m]:$m
