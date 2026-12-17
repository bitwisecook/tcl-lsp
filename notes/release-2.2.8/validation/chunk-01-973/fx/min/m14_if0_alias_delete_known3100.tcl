proc tgt {} {return 1}
interp alias {} h {} tgt
if {0} {interp alias {} h {}}
h
