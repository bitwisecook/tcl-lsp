proc f {a} {
    catch {puts [info level]}
}
proc g {} {
    f 1
}
g
