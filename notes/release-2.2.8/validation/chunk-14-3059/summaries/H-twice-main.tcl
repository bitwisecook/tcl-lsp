lappend auto_path {<SCRATCH>/v3059/run1/L/H-twice/ext/lib}
lappend auto_path {<SCRATCH>/v3059/run1/L/H-twice/alias/lib}
lappend auto_path {<SCRATCH>/v3059/run1/L/H-twice/d/../ext/lib}
source {<SCRATCH>/v3059/run1/L/H-twice/ext/src.tcl}
source {<SCRATCH>/v3059/run1/L/H-twice/alias/src.tcl}
source {<SCRATCH>/v3059/run1/L/H-twice/d/../ext/src.tcl}
puts [outproc]
srcproc 1 2
