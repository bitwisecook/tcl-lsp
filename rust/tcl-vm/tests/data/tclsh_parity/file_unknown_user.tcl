# #3542: what each `file` query answers for a path whose user does not exist
foreach path {~nosuchuserxxyy ~nosuchuserxxyy/f} {
    foreach member {exists readable writable executable isdirectory isfile owned size mtime atime type readlink} {
        puts "$member $path: [catch {file $member $path} m]:$m"
    }
    puts "stat $path: [catch {file stat $path s} m]:$m"
    puts "lstat $path: [catch {file lstat $path s} m]:$m"
    puts "delete $path: [catch {file delete $path} m]:$m"
    puts "delete a$path: [catch {file delete a$path} m]:$m"
}
