proc helper {} { return 1 }
proc a {} { puts [string length {[helper]}] }
a
