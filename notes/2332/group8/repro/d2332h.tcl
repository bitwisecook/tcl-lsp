set ::seen 0
proc x {} {return $::seen}
trace add variable ::seen read {apply {{args} {puts traced}}}
proc main {} {set unused [x]; puts ok}
main
