proc helper {} {return live}
proc dormant {} {rename ::helper {}}
puts [helper]
