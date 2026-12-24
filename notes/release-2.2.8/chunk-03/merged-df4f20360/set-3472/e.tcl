proc p {} { set n 41; try {set z 1} trap {A B} {n} - on error {k} - on ok {v} {puts done}; puts $n }
p
