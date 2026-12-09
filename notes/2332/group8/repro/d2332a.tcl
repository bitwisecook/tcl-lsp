set ::seen 1
proc x {} {return $::seen}
proc main {} {set a [x]; set ::seen 2; set b [x]; return "$a $b"}
puts [main]
