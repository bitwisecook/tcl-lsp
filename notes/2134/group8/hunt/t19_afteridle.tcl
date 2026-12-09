proc p {a} {if {$a} {return 1}; return 2}
after idle {puts [catch {p maybe} m]; puts $m}
update idletasks
puts [p 0]
