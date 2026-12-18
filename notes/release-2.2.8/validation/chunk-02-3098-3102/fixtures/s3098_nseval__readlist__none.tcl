proc Make {} {namespace eval :: {set absent 1}}
Make
puts [list $absent $absent]
