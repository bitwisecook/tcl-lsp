set m [namespace ensemble configure info -map]
dict set m class list
namespace ensemble configure info -map $m
puts [info class extra A]
