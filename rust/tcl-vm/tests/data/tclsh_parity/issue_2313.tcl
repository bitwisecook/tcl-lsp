# #2313: Both engines let `incr` create an unset variable under the 8.4 profile, where tclsh 8.4 raises an error
incr n
puts $n
