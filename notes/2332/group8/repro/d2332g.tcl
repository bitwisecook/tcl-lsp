namespace eval ns {variable v 0}
proc w {} {return $::ns::v}
trace add variable ::ns::v read {apply {{args} {puts traced}}}
proc main {} {set unused [w]; return ok}
puts [main]
