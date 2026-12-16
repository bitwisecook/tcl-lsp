proc p {} { set x 1; puts "a[unset x]b $x" }
p
