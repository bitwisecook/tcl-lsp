puts [catch {expr {!"abc"}} e]:$e; puts [catch {expr {!"abc" && 0}} e]:$e; proc p {a} {if {!$a && 0} {puts n}}; puts [catch {p abc} e]:$e; proc q {a} {if {!$a} {puts n}}; puts [catch {q abc} e]:$e
