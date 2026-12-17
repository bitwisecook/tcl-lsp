proc tgt {} {return 1}
interp alias {} h {} tgt
h
rename h h_moved
h
