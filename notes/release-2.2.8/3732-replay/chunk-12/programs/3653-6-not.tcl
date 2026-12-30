proc p {a} {if {!$a} {}}
puts [catch {p abc} e]:$e
proc q {a} {if {!$a && 0} {}}
puts [catch {q abc} e]:$e
