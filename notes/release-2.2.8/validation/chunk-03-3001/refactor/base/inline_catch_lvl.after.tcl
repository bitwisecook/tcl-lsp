proc f {a} {
    catch {puts [info level]}
}
proc g {} {
    catch {puts [info level]}
}
g
