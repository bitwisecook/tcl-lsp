proc New {} {interp create c}
proc Setup {} {New}
set cmd Setup
eval $cmd
interp eval c {set x 1}
puts ok
