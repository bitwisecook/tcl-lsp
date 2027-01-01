# `global` and `variable` without a name: an error before 8.6.
foreach command {global variable} {
    proc inside {} $command
    puts "$command: [catch inside message] $message"
    puts "$command: [catch $command message] $message"
    puts "$command: [catch {eval [list $command]} message] $message"
    rename $command renamed
    puts "$command: [catch renamed message] $message"
    rename renamed $command
}
