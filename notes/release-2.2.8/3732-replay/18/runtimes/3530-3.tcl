oo::class create C {method d n {if {$n==0} {return ok}; my d [incr n -1]}}
C create o; foreach n {100 200 300 330 400 900} {puts "$n [catch {o d $n} m] $m"}
