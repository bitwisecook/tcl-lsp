# #3480: Miscompile on Tcl 8.4 and 8.5: `\x20b` in a list element is read as `\x20` and `b`
puts [string length [lindex {a\x20b} 0]]
foreach e {a\x20b} {puts [string length $e]}
puts [regexp {^\x61b$} ab]
puts [regexp {^\x20b$} "\x0b"]
puts [regexp {^[\x61b]$} b]
puts [regsub {\x61b} "xabx" Q]
puts [string length "a\x20b"]
puts [regexp {^\x41$} A][regexp {^\x041$} A][regexp {^\u0041$} A]
puts [catch {regexp {\xzz} x} m]:$m
puts [regexp {^\x6g$} \x06g]
switch -regexp ab {^\\x61b$ {puts y} default {puts n}}
puts [catch {lsearch -regexp {ab b} {^\x61b$}} m]:$m
foreach p {{^\u41$} {^\u0041$} {^\U41$} {^\U00000041$} {^\u00411$} {^\x00000041$} {^\x10041$} {^\x100000041$} {[\x0041-\x0043]} {^\xg$}} {puts "$p [catch {regexp $p A} m] $m"}
puts [regexp {^\x0000041$} A][regexp -inline {\x0041b} "\x0b"][regsub -all {\x0041} ABA -]
