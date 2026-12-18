proc Lazy {a b c} {set ::absent 1}
proc Make {} {trace add variable ::absent read Lazy}
Make
puts [list $absent $absent]
