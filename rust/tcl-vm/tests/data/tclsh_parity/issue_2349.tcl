# #2349: runtime: `regexp` reports a failed match-variable store as `couldn't set match variable`; C Tcl leaves the variable's own error
array set m {}
catch {regexp {(a)} a m} r o
puts "$r | [dict get $o -errorcode]"
