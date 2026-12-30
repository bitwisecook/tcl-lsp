oo::class create S {constructor {} {yield in}; destructor {puts dead}}
coroutine q S create s; puts a; rename q {}; puts b; puts [info commands s]:; 
