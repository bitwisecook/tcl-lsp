proc a {} {return 1}
set x [rename a b]
a
b
