# usage: runvs.sh NAME... ; load rule, attach to tl228_vs (or _vsl for ssl), one GET / kept-alive pair, print body+logs, detach, delete
cd "$(dirname "$0")"
tar cf - "${@/%/.irul}" | ssh -F ssh_config lab3 'rm -rf /var/tmp/tl228 && mkdir -p /var/tmp/tl228 && tar xf - -C /var/tmp/tl228 2>/dev/null'
for n in "$@"; do
 echo "== $n"
 VS=tl228_vs; case $n in hear*) VS=tl228_vsl;; esac
 L=$(ssh -F ssh_config lab3 "cd /var/tmp/tl228; { echo 'ltm rule /Common/tl228_$n {'; cat $n.irul; echo '}'; } > $n.conf; tmsh load sys config merge file /var/tmp/tl228/$n.conf >o 2>&1 && tmsh modify ltm virtual $VS rules { tl228_$n } >>o 2>&1; echo rc=\$? >&2; grep -vE '^Loading|^  /var/tmp|^\$' o >&2; wc -l < /var/log/ltm" 2>/tmp/tl228.err); cat /tmp/tl228.err
 case $n in
  vwile0|vwile1) T='curl -s -m 5 -o /dev/null -o /dev/null -w "%{http_code} conns=%{num_connects}\n" http://192.0.2.228/ http://192.0.2.228/';;
  acrcv*|ervft*|uzgtc*) T='python3 -c "import socket,time;s=socket.create_connection((\"192.0.2.228\",80),5);time.sleep(1);s.close();print(\"held 1s\")"';;
  hear*) T='curl -sk -m 8 --tls-max 1.2 -w "%{http_code}\n" https://192.0.2.228:443/';;
  ioaf*) T='curl -s -m 5 http://192.0.2.228/; curl -s -m 5 http://192.0.2.228/';;
  *) T='curl -s -m 5 -w "%{http_code}\n" http://192.0.2.228/; echo exit=$?';;
 esac
 ssh -o BatchMode=yes dev "$T"
 sleep 2; ssh -F ssh_config lab3 "tail -n +$((L+1)) /var/log/ltm | grep -E 'tl228_$n' | sed 's/^.*Rule/Rule/;s/^.*TCL error/TCL error/'; tmsh modify ltm virtual $VS rules none"
done
