# #3257: TclVM: `yield` through an interp alias fails with "cannot yield: C stack busy"
interp alias {} pause {} yield
proc steps {} { pause a; return done }
puts [coroutine first steps]
puts [first]
