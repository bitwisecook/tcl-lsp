proc New {} {interp create c}
proc Mid {} {New}
proc Top {} {Mid}
set cmd Top
$cmd
interp eval c {set x 1}
puts ok
