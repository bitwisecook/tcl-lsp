proc helper {x} {return $x}
proc other {x} {return $x}
proc top2 {} {set cmd other; $cmd B}
set cmd helper
puts [$cmd A]
puts [top2]
