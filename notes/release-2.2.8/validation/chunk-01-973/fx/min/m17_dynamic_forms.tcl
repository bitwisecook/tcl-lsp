proc h {} {return 1}
rename h {}
eval "h 1"
{*}[list h]
set cmd h
$cmd
