proc helper {} {return first}
puts [helper]
rename helper {}
puts [catch {helper}]
proc helper {} {return revived}
puts [helper]
