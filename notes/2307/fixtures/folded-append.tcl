proc p {} {set v a; append v b}
set c p
puts [$c]
