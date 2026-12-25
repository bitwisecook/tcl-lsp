proc g {} {yield; return 1}
coroutine llength g
llength
interp create string
string eval {set x 1}
