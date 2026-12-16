namespace eval lib {
    proc format args {return imported}
    namespace export format
}
catch {namespace import ::lib::format}
puts [catch {format %b 5}] ;# BUILTIN
