# A repeat count too large for the release is refused before anything is allocated.
# The counts ask for more than any address space holds: a host may grant less (#3848).
foreach {text count} {
    ab 100000000000000000
    ab 9223372036854775807
    ab 99999999999999999999
    {} 100000000000000000
    ab -1
    ab 3
    ab x
} {
    puts [list $text $count [catch {string repeat $text $count} message] $message]
}
proc repeated {text count} {string repeat $text $count}
puts [list [catch {repeated abc 100000000000000000} message] $message]
puts [list [catch {repeated \u00e9 9223372036854775807} message] $message]
