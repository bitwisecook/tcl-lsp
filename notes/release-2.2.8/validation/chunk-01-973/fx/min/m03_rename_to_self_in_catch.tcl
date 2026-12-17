proc a {} {return 1}
catch {rename a a}
a
