# The operands each release prints for a subcommand called with too few or too
# many words.
namespace eval z {}
foreach {z::c z::subs} {
    string {bytelength cat compare equal first index insert is last length map match range repeat replace reverse tolower totitle toupper trim trimleft trimright wordend wordstart}
    info {args body class cmdcount cmdtype commands complete coroutine default exists functions globals hostname level library loaded locals nameofexecutable object patchlevel procs script sharedlibextension tclversion vars}
    dict {append create exists get getdef getwithdefault incr info keys lappend map merge remove set size unset values}
    namespace {children code current delete eval exists export forget import inscope origin parent path qualifiers tail upvar which}
    encoding {convertfrom convertto dirs names system profiles}
    binary {decode encode format scan}
    clock {clicks format microseconds milliseconds scan seconds}
    interp {alias aliases bgerror cancel children debug delete exists expose hidden hide invokehidden issafe limit marktrusted recursionlimit share target transfer}
    trace {add remove info variable vdelete vinfo}
    package {forget ifneeded names present provide require unknown vcompare versions vsatisfies prefer}
    after {cancel idle info}
    file {dirname executable exists extension isdirectory isfile join mtime nativename normalize pathtype readable rootname separator size split tail writable}
} {
    if {[info commands $z::c] == ""} continue
    foreach z::s $z::subs {
        foreach z::a {{} {a b c d e f g h i j}} {
            if {[catch {eval [list $z::c $z::s] $z::a} z::m] && [string match "wrong # args*" $z::m]} {
                puts "$z::c $z::s [llength $z::a]: $z::m"
            }
        }
    }
}
foreach format {hex base64 uuencode} {
    catch {binary encode $format} message
    puts $message
    catch {binary decode $format} message
    puts $message
}
catch {binary encode base64 -maxlen 3 a b} message
puts $message
catch {binary encode base64 -max 3 a} message
puts $message
catch {binary decode base64 -x a} message
puts $message
foreach script {
    {info x} {file x} {file e} {binary x} {encoding c} {namespace x} {clock s}
    {string x} {array x y} {interp x} {package x} {binary encode x y}
} {
    # Neither runtime has `encoding user` or 9.1's `clock monotonic`.
    if {[info tclversion] >= 9.0 && [regexp {encoding|clock} $script]} continue
    set errorCode {}
    catch $script message
    puts [list $script $message $errorCode]
}
