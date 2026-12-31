cd /tmp; O=/home/user/out/check-860b3b8f; W=/mnt/project-files/release-2.2.8/woo11; export SHOW=99999 J=4
ONLY='^(cls\.(create|later)|sing\.create)\.' python3 $W/p.py 9.0 p11w p10q > $O/cls-9.0.txt 2>&1; echo CLS
ONLY='^fwd\.(create|ns)\..*\.(0|1|2|3|7|8)$' python3 $W/p.py 9.0 p11w p10q > $O/fwd-9.0.txt 2>&1; echo FWD
ONLY='^(help[a-z0-9]*|inh)\.create\.' python3 $W/p.py 9.0 p11w p10q > $O/help-9.0.txt 2>&1; echo HELP
ONLY='^(fwd\.create\..*\.7$|obj\.)' python3 $W/p.py 9.0 p10q > $O/fwdold-9.0.txt 2>&1; echo OLD
ONLY='^(fwd\.create\..*\.7$|obj\.)' python3 $W/p.py 9.0 p11w > $O/fwdnew-9.0.txt 2>&1; echo NEW
