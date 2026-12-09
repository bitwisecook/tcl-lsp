proc New {} {interp create c}
proc Setup {} {New}
Setup
interp eval c {puts [set x VALUE]}
catch {New}
