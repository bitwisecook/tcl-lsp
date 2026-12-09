proc p {a} {if {$a} {return 1}; return 2}
foreach c [info commands p*] {puts [catch {$c maybe} m]; puts $m}
puts [p 0]
