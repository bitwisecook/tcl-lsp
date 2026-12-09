package require tcltest
namespace import ::tcltest::*
test MpfitClassTest-9 {test procedure of optimization errors handling} -constraints {isInterface isMpfit} -setup {
    set x [list -1.7237128 1.8712276]
    set y [list 1.9000429e-01 6.5807428]
    set ey [list 0.07 0.07]
    set pdata [dict create x $x y $y ey $ey]
} -body {
    catch {set optimizer [Mpfit new -funct {} -m 10 -pdata $pdata]} errorStr
    return $errorStr
} -result {Function must have a name, empty string was provided} -cleanup {
    unset x y ey pdata errorStr
}
