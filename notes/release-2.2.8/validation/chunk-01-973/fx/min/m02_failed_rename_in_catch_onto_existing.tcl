proc a {} {return 1}
proc b {} {return 2}
catch {rename a b}
a
