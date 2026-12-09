proc g {} {return [h]}
proc h {} {return first}
proc c {} {set r [g]; return $r}
puts [c]
proc h {} {return second}
puts [c]
