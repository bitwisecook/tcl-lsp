proc t {} {dict for {k v} {a 1} {tailcall list a}}
puts [catch t m]:$m
