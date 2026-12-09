proc x {} {return $::seen}
proc main {} {set unused [x]; return ok}
puts [main]
