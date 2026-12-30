# The trace of a script that is a list with one command.
proc p {} {error x}
proc t s {catch {uplevel #0 $s}; puts $::errorInfo\n}
t [list p]; t "p"; t [list p 1]; t [list nope]
proc t s {catch {uplevel 1 $s}; puts $::errorInfo\n}
t [list p]; t "p"; t [list p 1]; t [list nope]
proc t s {catch {eval $s}; puts $::errorInfo\n}
t [list p]; t "p"; t [list p 1]; t [list nope]
proc t s {catch {namespace eval :: $s}; puts $::errorInfo\n}
t [list p]; t "p"; t [list p 1]; t [list nope]
proc t s {catch {uplevel #0 p}; puts $::errorInfo\n;catch {uplevel #0 p 1}; puts $::errorInfo\n;catch {eval p 1}; puts $::errorInfo\n; catch {namespace eval :: p 1}; puts $::errorInfo\n}
t 1
proc t s {uplevel #0 $s; return}
catch {t [list p]}; puts $errorInfo
