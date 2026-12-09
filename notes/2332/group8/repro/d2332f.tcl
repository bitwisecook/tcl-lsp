proc x {} {return [set ::seen]}
proc main {} {set unused [x]; return ok}
puts [main]
