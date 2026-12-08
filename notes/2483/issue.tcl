foreach v {1e-320 1e-400 1e400 -1e400 2e-310 1e300} {
    set x $v
    set ::errorCode NONE; catch {expr {$x*1}} r;          puts "$v mul   <$r>"
    set ::errorCode NONE; catch {expr {sin($x)}} r;       puts "$v sin   <$r>"
    set ::errorCode NONE; catch {format %f $x} r;         puts "$v fmt   <$r> $::errorCode"
    set ::errorCode NONE; catch {lsort -real [list $x 1]} r; puts "$v lsort <$r> $::errorCode"
    set ::errorCode NONE; catch {lsearch -real [list $x 1] 1} r; puts "$v lsearch <$r> $::errorCode"
    set ::errorCode NONE; catch {lsearch -real -sorted [list 0 $x 2] 1} r; puts "$v lsearchs <$r> $::errorCode"
    puts "$v lt <[expr {$x < 1}]> eq <[expr {$x == 0}]> ne <[expr {$x != $x}]>"
}
proc p {} {
    foreach v {1e-320 1e-400 1e400} {
        set x $v
        catch {format %e $x} r;  puts "p $v fmt <$r>"
        catch {lsort -real -decreasing [list 1 $x]} r; puts "p $v lsort <$r>"
        puts "p $v lt <[expr {$x < 1}]> eq <[expr {$x == 0}]> ge <[expr {1 >= $x}]>"
        if {$x < 1} {puts "p $v if-lt"} else {puts "p $v if-ge"}
    }
}
p
