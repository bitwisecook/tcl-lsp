package require tcltest
namespace import ::tcltest::*
test caught-1 {} -setup {
    set pdata [dict create x 1]
} -body {
    catch {set optimizer [Mpfit new -pdata $missing]} errorStr
    return $errorStr
} -result {} -cleanup {
    unset pdata errorStr
}
