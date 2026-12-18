interp alias {} Make {} set ::absent 1
Make
puts [list $absent $absent]
