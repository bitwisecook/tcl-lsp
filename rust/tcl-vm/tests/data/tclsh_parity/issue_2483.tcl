# #2483: 8.4: an out-of-range double held as a string is accepted as a number by both engines, where tclsh 8.4 refuses it
foreach v {1e-320 1e-400 1e400} {
    set x $v
    catch {expr {$x*1}} r;          puts "$v mul   <$r>"
    catch {expr {sin($x)}} r;       puts "$v sin   <$r>"
    catch {format %f $x} r;         puts "$v fmt   <$r>"
    catch {lsort -real [list $x 1]} r; puts "$v lsort <$r>"
    puts "$v lt <[expr {$x < 1}]>"
}
