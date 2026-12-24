puts [string length [lindex {a\x20b} 0]]
foreach e {a\x20b} {puts [string length $e]}
puts [string length "a\x20b"]:[string length [subst {a\x20b}]]
puts [regexp {^\x61b$} ab]
