namespace eval ns {
    proc string {subcommand argument} {return local}
    proc length {} {return [string le abc]}
}
puts [ns::length]
