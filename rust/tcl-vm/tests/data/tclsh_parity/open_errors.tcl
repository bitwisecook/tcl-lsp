# The reason and the error code of an `open` that fails.
set errorCode {}
foreach {name access} {
    / w  /nonexistent/x w  /nonexistent r  /dev/null {RDWR CREAT EXCL}  /dev/null/x r
} {
    puts [catch {open $name $access} m]:$m:$errorCode
}
