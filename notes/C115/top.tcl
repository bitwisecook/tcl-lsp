proc helper {x} {return $x}
proc other {x} {return $x}
proc top {} {set cmd other; $cmd B}
set cmd helper
puts [$cmd A]
puts [top]
