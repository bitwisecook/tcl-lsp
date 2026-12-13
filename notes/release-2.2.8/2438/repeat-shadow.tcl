namespace eval example {
    proc string {subcommand args} {
        return [::string repeat a 10]
    }
    puts [::string index [string repeat a 3] 9]
}
