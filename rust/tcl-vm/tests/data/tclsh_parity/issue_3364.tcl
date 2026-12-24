# #3364: TclVM: `tailcall` in a `dict for` or `dict with` body fails
proc t {} {dict for {k v} {a 1} {tailcall list a}}
puts [catch t m]:$m
